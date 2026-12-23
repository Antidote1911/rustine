//! Motifs Search & Replace tirés de deux versions d'un fichier.

use iced_x86::{Decoder, DecoderOptions, FlowControl, OpKind, Register};
use rustine_core::binary::*;
use rustine_core::model::{AddrMode, SnrEntry};
use std::ops::Range;

const LONGEST: usize = 256;
const MOST_CLUSTERS: usize = 2000;

#[derive(Clone, Copy, Debug)]
pub struct Rules {
    pub min_length: usize,
    /// Octets remplacés par des jokers, dans du code x86 seulement.
    pub memory: bool,
    pub calls: bool,
    pub conditional: bool,
}
impl Default for Rules {
    fn default() -> Self {
        Self { min_length: 16, memory: true, calls: true, conditional: true }
    }
}

/// Marque les octets d'adresses et de sauts des instructions de cette zone.
fn mark_wildcards(d: &[u8], im: &Image, s: &Section, rules: &Rules, zone: Range<usize>, wild: &mut [bool]) {
    let (start, end) = (s.raw as usize, (s.raw + s.size) as usize);
    // Le désassemblage x86 se resynchronise seul après quelques instructions : on part un peu avant.
    let mut at = start.max(zone.start.saturating_sub(128));
    while at < end.min(zone.end) {
        let mut decoder = Decoder::new(if im.is64 { 64 } else { 32 }, &d[at..end.min(at + 16)], DecoderOptions::NONE);
        let i = decoder.decode();
        if i.is_invalid() {
            at += 1;
            continue;
        }
        let c = decoder.get_constant_offsets(&i);
        let mut mark = |offset: usize, size: usize| wild[at + offset..at + offset + size].fill(true);
        let fixed_address = [Register::None, Register::RIP, Register::EIP].contains(&i.memory_base());
        if rules.memory && c.displacement_size() >= 4 && fixed_address {
            mark(c.displacement_offset(), c.displacement_size())
        }
        if c.immediate_size() >= 4 {
            let branch = i.op_kinds().any(|k| matches!(k, OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64));
            let wanted = if branch {
                if i.flow_control() == FlowControl::ConditionalBranch { rules.conditional } else { rules.calls }
            } else {
                // « push offset ... »
                let immediate = (0..i.op_count()).find_map(|n| i.try_immediate(n).ok());
                rules.memory && im.base >= 0x10000 && immediate.is_some_and(|v| im.to_offset(v, AddrMode::Va).is_some())
            };
            if wanted {
                mark(c.immediate_offset(), c.immediate_size())
            }
        }
        at += i.len()
    }
}

/// Les motifs, et des remarques.
pub fn generate_patterns(a: &[u8], b: &[u8], rules: &Rules) -> Result<(Vec<SnrEntry>, Vec<String>), String> {
    if a.len() != b.len() {
        let text = "The files have different sizes: Search and Replace can't change the size of a file. Use an Offset Patch.";
        return Err(tr!(text).into());
    }
    if !(1..=LONGEST).contains(&rules.min_length) {
        return Err(tr!("Minimum pattern length must be between 1 and 256.").into());
    }
    // Groupes de différences proches.
    let changed = |i: usize| a[i] != b[i];
    let mut clusters: Vec<Range<usize>> = vec![];
    for i in (0..a.len()).filter(|&i| changed(i)) {
        match clusters.last_mut() {
            Some(c) if i - c.end < rules.min_length => c.end = i + 1,
            _ => clusters.push(i..i + 1),
        }
        if clusters.len() > MOST_CLUSTERS {
            return Err(tr!("Too many differences between these files. Use an Offset Patch.").into());
        }
    }
    if clusters.is_empty() {
        return Err(tr!("The files are identical.").into());
    }
    let mut wild = vec![false; a.len()];
    if let Some(im) = Image::parse(a).filter(|im| im.x86 && (rules.memory || rules.calls || rules.conditional)) {
        for c in &clusters {
            for s in im.sections.iter().filter(|s| s.code && (s.raw..s.raw + s.size).contains(&(c.start as u64))) {
                mark_wildcards(a, &im, s, rules, c.start.saturating_sub(LONGEST)..c.end + LONGEST, &mut wild)
            }
        }
    }

    let (mut entries, mut notes) = (vec![], vec![]);
    for c in clusters {
        let make = |zone: Range<usize>| {
            // Octets d'un autre groupe : déjà remplacés, ou pas encore, selon l'ordre.
            let search = zone.clone().map(|i| (!wild[i] && (!changed(i) || c.contains(&i))).then_some(a[i]));
            let replace = zone.clone().map(|i| (changed(i) && c.contains(&i)).then_some(b[i]));
            (Pattern(search.collect()), Pattern(replace.collect()))
        };
        let mut zone = c.clone();
        let grow = |z: &mut Range<usize>, n: usize| {
            // moitié avant, moitié après
            let before = z.start.min(n / 2);
            z.start -= before;
            z.end = a.len().min(z.end + n - before)
        };
        let missing = rules.min_length.saturating_sub(zone.len());
        grow(&mut zone, missing);
        let (mut search, mut replace, unique) = loop {
            let (s, r) = make(zone.clone());
            let unique = find_pattern(a, &s, 2).len() == 1;
            if unique || zone.len() >= LONGEST.max(c.len() + 64) || zone == (0..a.len()) {
                break (s, r, unique);
            }
            grow(&mut zone, 8)
        };
        let place = hex(c.start as u64);
        let mut nth = 0;
        if !unique {
            let all = find_pattern(a, &search, 0);
            let Some(i) = all.iter().position(|&h| h == zone.start) else {
                notes.push(tr!("%1: no usable pattern (only wildcards)", place));
                continue;
            };
            nth = i as u32 + 1;
            notes.push(tr!("%1: pattern found %2 times, only match %3 is patched", place, all.len(), nth))
        }
        normalize_patterns(&mut search, &mut replace);
        entries.push(SnrEntry { search: search.to_string(), replace: replace.to_string(), nth, comment: format!("@ {place}") })
    }
    // Contrôle : rejouer les motifs doit redonner exactement le fichier modifié.
    if replay(a, &entries) != b {
        notes.push(tr!("WARNING: these patterns do not reproduce the patched file exactly. Use a longer minimum length.").into())
    }
    Ok((entries, notes))
}

/// Le fichier après tous ces remplacements.
pub fn replay(a: &[u8], entries: &[SnrEntry]) -> Vec<u8> {
    let mut d = a.to_vec();
    for e in entries {
        if let (Some(s), Some(r)) = (Pattern::parse(&e.search), Pattern::parse(&e.replace)) {
            search_and_replace(&mut d, &s, &r, e.nth);
        }
    }
    d
}
