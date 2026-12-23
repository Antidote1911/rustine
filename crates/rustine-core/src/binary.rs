//! Octets : motifs à jokers, empreintes, en-têtes PE / ELF, comparaison de fichiers.

use crate::Bytes;
use crate::model::{AddrMode, OffsetEntry};
use memchr::memmem;

/// Un octet, ou `None` pour un joker.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pattern(pub Vec<Option<u8>>);

impl Pattern {
    /// Accepte « AB ?? 01 », « AB??01 », « ** », « 0xAB, 0x01 », « \xAB\x01 ». `None` : format invalide ou vide.
    pub fn parse(text: &str) -> Option<Self> {
        let nibble = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        let wild = |c: u8| c == b'?' || c == b'*';
        let t = text.as_bytes();
        let mut p = vec![];
        let mut i = 0;
        while i < t.len() {
            let (c, n) = (t[i], t.get(i + 1).copied().unwrap_or(b' '));
            if c.is_ascii_whitespace() || c == 0x0B || b",;-|".contains(&c) {
                i += 1
            } else if (c == b'0' || c == b'\\') && (n | 32) == b'x' {
                i += 2
            } else if wild(c) {
                p.push(None);
                i += if wild(n) { 2 } else { 1 } // « ? » seul ou « ?? »
            } else {
                p.push(Some(nibble(c)? << 4 | nibble(n)?));
                i += 2
            }
        }
        (!p.is_empty()).then_some(Self(p))
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn fixed(&self) -> usize {
        self.0.iter().flatten().count()
    }
    pub fn fits(&self, d: &[u8]) -> bool {
        d.len() >= self.len() && self.0.iter().zip(d).all(|(p, b)| p.is_none_or(|p| p == *b))
    }
    pub fn pad(&mut self, len: usize) {
        self.0.resize(self.len().max(len), None)
    }
    /// Pose les octets fixes sur `d`, sans déborder.
    pub fn apply(&self, d: &mut [u8]) {
        self.0.iter().zip(d).for_each(|(p, b)| *b = p.unwrap_or(*b))
    }
    /// Ce motif après le remplacement `r`.
    pub fn replaced(&self, r: &Self) -> Self {
        Self(self.0.iter().zip(&r.0).map(|(s, r)| r.or(*s)).collect())
    }
}
impl std::fmt::Display for Pattern {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        for (i, b) in self.0.iter().enumerate() {
            f.write_str(if i > 0 { " " } else { "" })?;
            match b {
                Some(b) => write!(f, "{b:02X}")?,
                None => f.write_str("??")?,
            }
        }
        Ok(())
    }
}

/// Complète le plus court avec des « ?? », puis retire aux deux bouts les positions ignorées des deux côtés.
pub fn normalize_patterns(a: &mut Pattern, b: &mut Pattern) {
    let len = a.len().max(b.len());
    a.pad(len);
    b.pad(len);
    let used = |i: &usize| a.0[*i].is_some() || b.0[*i].is_some();
    // Que des jokers : laissé tel quel, refusé ailleurs.
    let (Some(from), Some(to)) = ((0..len).find(used), (0..len).rfind(used)) else { return };
    for p in [a, b] {
        p.0.truncate(to + 1);
        p.0.drain(..from);
    }
}

/// On cherche d'abord la plus longue suite d'octets fixes.
struct Finder<'a> {
    pattern: &'a Pattern,
    run: usize,
    key: memmem::Finder<'a>,
    usable: bool,
}
impl<'a> Finder<'a> {
    fn new(pattern: &'a Pattern) -> Self {
        let (mut run, mut best, mut start) = (0, 0, 0);
        for i in 0..=pattern.len() {
            if i == pattern.len() || pattern.0[i].is_none() {
                if i - start > best {
                    (run, best) = (start, i - start)
                }
                start = i + 1;
            }
        }
        let key: Vec<u8> = pattern.0[run..run + best].iter().flatten().copied().collect();
        Self { pattern, run, key: memmem::Finder::new(&key).into_owned(), usable: best > 0 }
    }
    fn find(&self, d: &[u8], mut from: usize) -> Option<usize> {
        if !self.usable || self.pattern.len() > d.len() {
            return None;
        }
        let last = d.len() - self.pattern.len();
        while from <= last {
            from += self.key.find(&d[from + self.run..])?;
            if from > last {
                break;
            }
            if self.pattern.fits(&d[from..]) {
                return Some(from);
            }
            from += 1;
        }
        None
    }
}

/// Positions de `p` dans `d`, chevauchements compris. `limit` : 0 = toutes.
pub fn find_pattern(d: &[u8], p: &Pattern, limit: usize) -> Vec<usize> {
    let f = Finder::new(p);
    let mut out = vec![];
    let mut at = 0;
    while let Some(hit) = f.find(d, at) {
        out.push(hit);
        if out.len() == limit {
            break;
        }
        at = hit + 1;
    }
    out
}

/// Moteur de dUP 2 : après un remplacement, la recherche reprend à l'octet suivant. `nth` = 0 : toutes les
/// occurrences. Renvoie les positions modifiées.
pub fn search_and_replace(d: &mut [u8], search: &Pattern, replace: &Pattern, nth: u32) -> Vec<usize> {
    let f = Finder::new(search);
    let (mut out, mut at, mut n) = (vec![], 0, 0);
    while let Some(hit) = f.find(d, at) {
        at = hit + 1;
        n += 1;
        if nth != 0 && n != nth {
            continue;
        }
        replace.apply(&mut d[hit..]);
        out.push(hit);
        if nth != 0 {
            break;
        }
    }
    out
}

pub fn crc32(d: &[u8]) -> u32 {
    crc32fast::hash(d)
}
/// Hexadécimal majuscule.
pub fn md5(d: &[u8]) -> String {
    format!("{:X}", ::md5::compute(d))
}
pub fn hex(v: u64) -> String {
    format!("{v:08X}")
}
/// Préfixe 0x facultatif.
pub fn parse_hex(text: &str) -> Option<u64> {
    let s: String = text.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let s = if s.len() > 2 { s.strip_prefix("0x").or(s.strip_prefix("0X")).unwrap_or(&s) } else { &s };
    if s.is_empty() || s.len() > 16 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(s, 16).ok()
}

/// Petit-boutiste ; zéro hors du fichier.
fn le(b: &[u8], at: u64, n: u64) -> u64 {
    let end = at.checked_add(n).filter(|&e| e <= b.len() as u64);
    end.map_or(0, |e| b[at as usize..e as usize].iter().rev().fold(0, |v, &x| v << 8 | u64::from(x)))
}

#[derive(Clone, Copy, Debug)]
pub struct Section {
    pub rva: u64,
    pub raw: u64,
    pub size: u64,
    pub code: bool,
}

/// Sections d'un PE ou segments chargés d'un ELF.
#[derive(Clone, Debug, Default)]
pub struct Image {
    pub pe: bool,
    pub is64: bool,
    pub x86: bool,
    pub base: u64,
    pub headers: u64,
    /// PE : position de OptionalHeader.CheckSum.
    pub checksum_at: usize,
    pub sections: Vec<Section>,
}

impl Image {
    pub fn parse(d: &[u8]) -> Option<Self> {
        let len = d.len() as u64;
        let mut im = Self::default();
        if len >= 0x40 && d.starts_with(b"MZ") {
            let pe = le(d, 0x3C, 4);
            if le(d, pe, 4) != 0x4550 {
                return None;
            }
            let (machine, count, opt_size, opt) = (le(d, pe + 4, 2), le(d, pe + 6, 2), le(d, pe + 20, 2), pe + 24);
            let magic = le(d, opt, 2);
            if (magic != 0x10B && magic != 0x20B) || opt + 0x44 > len {
                return None;
            }
            im.pe = true;
            im.is64 = magic == 0x20B;
            im.x86 = machine == 0x14C || machine == 0x8664;
            im.base = if im.is64 { le(d, opt + 24, 8) } else { le(d, opt + 28, 4) };
            im.headers = le(d, opt + 60, 4).min(len);
            im.checksum_at = opt as usize + 64;
            for i in 0..count {
                let s = opt + opt_size + i * 40;
                if s + 40 > len {
                    return None;
                }
                let raw = le(d, s + 20, 4) & !0x1FF;
                let size = le(d, s + 16, 4).min(len.saturating_sub(raw));
                if size > 0 {
                    im.sections.push(Section { rva: le(d, s + 12, 4), raw, size, code: le(d, s + 36, 4) & 0x2000_0020 != 0 })
                }
            }
            return Some(im);
        }
        if len >= 0x34 && d.starts_with(b"\x7FELF") && d[5] == 1 {
            im.is64 = d[4] == 2;
            let machine = le(d, 0x12, 2);
            im.x86 = machine == 3 || machine == 62;
            let pick = |wide: (u64, u64), narrow: (u64, u64)| if im.is64 { wide } else { narrow };
            let field = |(at, n)| le(d, at, n);
            let phoff = field(pick((0x20, 8), (0x1C, 4)));
            let entry = field(pick((0x36, 2), (0x2A, 2)));
            let count = field(pick((0x38, 2), (0x2C, 2)));
            let mut low = u64::MAX;
            let mut sections = vec![];
            for i in 0..count {
                let p = phoff.wrapping_add(i * entry);
                if p > len || len - p < if im.is64 { 56 } else { 32 } {
                    return None;
                }
                let at = |(o, n)| le(d, p + o, n);
                if at((0, 4)) != 1 {
                    continue; // PT_LOAD
                }
                let (raw, va) = (at(pick((8, 8), (4, 4))), at(pick((16, 8), (8, 4))));
                let (size, flags) = (at(pick((32, 8), (16, 4))), at(pick((4, 4), (24, 4))));
                low = low.min(va);
                if raw < len && size > 0 {
                    sections.push(Section { rva: va, raw, size: size.min(len - raw), code: flags & 1 != 0 })
                }
            }
            if sections.is_empty() {
                return None;
            }
            im.base = low & !0xFFF;
            sections.iter_mut().for_each(|s| s.rva -= im.base);
            im.sections = sections;
            return Some(im);
        }
        None
    }

    /// Adresse -> position dans le fichier.
    pub fn to_offset(&self, a: u64, mode: AddrMode) -> Option<u64> {
        let a = match mode {
            AddrMode::File => return Some(a),
            AddrMode::Va => a.checked_sub(self.base)?,
            AddrMode::Rva => a,
        };
        let s = self.sections.iter().find(|s| a >= s.rva && a - s.rva < s.size);
        s.map(|s| s.raw + (a - s.rva)).or((a < self.headers).then_some(a))
    }
    pub fn to_address(&self, offset: u64, mode: AddrMode) -> Option<u64> {
        let add = match mode {
            AddrMode::File => return Some(offset),
            AddrMode::Va => self.base,
            AddrMode::Rva => 0,
        };
        let s = self.sections.iter().find(|s| offset >= s.raw && offset - s.raw < s.size);
        s.map(|s| s.rva + (offset - s.raw)).or((offset < self.headers).then_some(offset)).map(|a| a.wrapping_add(add))
    }
}

/// Faux : pas un PE.
pub fn fix_pe_checksum(d: &mut [u8]) -> bool {
    let Some(im) = Image::parse(d).filter(|im| im.pe) else { return false };
    let at = im.checksum_at;
    d[at..at + 4].fill(0);
    let mut sum = 0u64;
    for w in d.chunks(2) {
        sum += u64::from(w[0]) | w.get(1).map_or(0, |&b| u64::from(b) << 8);
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    sum = (sum & 0xFFFF) + (sum >> 16);
    let total = (sum + d.len() as u64) as u32;
    d[at..at + 4].copy_from_slice(&total.to_le_bytes());
    true
}

/// Différences entre deux fichiers ; les octets ajoutés comparent à 0 (le fichier est d'abord agrandi).
/// Renvoie aussi le nombre de différences sans adresse dans le mode demandé.
pub fn compare_files(a: &[u8], b: &[u8], mode: AddrMode) -> (Vec<OffsetEntry>, usize) {
    let image = if mode == AddrMode::File { Some(Image::default()) } else { Image::parse(b) };
    let (mut out, mut skipped) = (vec![], 0);
    for (i, &new_byte) in b.iter().enumerate() {
        let old_byte = a.get(i).copied().unwrap_or(0);
        if old_byte == new_byte {
            continue;
        }
        match image.as_ref().and_then(|im| im.to_address(i as u64, mode)) {
            Some(offset) => out.push(OffsetEntry { offset, old_byte, new_byte }),
            None => skipped += 1,
        }
    }
    (out, skipped)
}

/// `Vec` d'octets d'un texte en UTF-16LE terminé par un zéro.
pub fn wide(s: &str) -> Bytes {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}
pub fn from_wide(d: &[u8]) -> Vec<u16> {
    d.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect()
}
