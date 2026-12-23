//! [Loader] : lance un programme et modifie sa mémoire.

use super::files::places;
use super::*;
use crate::binary::{self, Pattern, hex};
use crate::host::{Launch, LiveProcess, Loaded};
use std::time::{Duration, Instant};

struct MemoryPatch<'a> {
    entry: &'a LoaderEntry,
    label: String,
    search: Pattern,
    replace: Pattern,
    /// Octets après modification.
    done: Pattern,
    /// Ce qu'on en dira dans le journal.
    status: String,
    ok: bool,
}

impl MemoryPatch<'_> {
    /// Essaie une modification. `last` : dernier essai, on accepte des octets déjà modifiés dans le fichier.
    fn attempt(&mut self, process: &mut dyn LiveProcess, modules: &[Loaded], library: &str, last: bool) {
        self.status = if library.is_empty() { msg!("not found.") } else { msg!("library not loaded: {1}", library) };
        let mut hits = vec![];
        let mut already = false;
        for m in modules {
            if if library.is_empty() { !m.main } else { !text::matches_whole(&m.name, library, false, true, true) } {
                continue;
            }
            self.status = msg!("not found.");
            let stop = if self.entry.use_address {
                self.at_address(process, m, &mut hits, &mut already)
            } else {
                self.in_regions(process, m, last, &mut hits, &mut already)
            };
            if stop || !hits.is_empty() {
                break;
            }
        }
        self.ok = !hits.is_empty() || (already && (last || self.entry.use_address));
        if !hits.is_empty() {
            let (places, more) = places(hits.into_iter());
            self.status = msg!("patched") + &places + &more
        } else if self.ok {
            self.status = msg!("already patched.")
        }
    }

    /// Vrai : inutile de chercher dans un autre module.
    fn at_address(&mut self, process: &mut dyn LiveProcess, m: &Loaded, hits: &mut Vec<u64>, already: &mut bool) -> bool {
        let at = m.base.wrapping_add(self.entry.address);
        let mut d = vec![0; self.search.len()];
        if !process.read(at, &mut d) {
            self.status = msg!("invalid address.");
            return false;
        }
        if self.search.fits(&d) {
            self.replace.apply(&mut d);
            if process.write(at, &d) { hits.push(self.entry.address) } else { self.status = msg!("can't write to the memory.") }
        } else if self.done.fits(&d) {
            *already = true
        } else {
            self.status = msg!("wrong bytes at {1}.", hex(self.entry.address))
        }
        true
    }

    fn in_regions(&mut self, process: &mut dyn LiveProcess, m: &Loaded, last: bool, hits: &mut Vec<u64>, already: &mut bool) -> bool {
        let nth = self.entry.nth;
        let mut before = 0; // occurrences des régions précédentes
        // Des régions qui se suivent n'en font qu'une : un motif peut être à cheval.
        for run in m.regions.chunk_by(|a, b| a.0 + a.1 == b.0) {
            let at = run[0].0;
            let mut d = vec![0; run.iter().map(|r| r.1 as usize).sum()];
            if !process.read(at, &mut d) {
                continue;
            }
            if nth > 0 {
                let n = binary::find_pattern(&d, &self.search, (nth - before) as usize).len() as u32;
                if before + n < nth {
                    before += n;
                    *already |= last && !binary::find_pattern(&d, &self.done, 1).is_empty();
                    continue;
                }
            }
            for o in binary::search_and_replace(&mut d, &self.search, &self.replace, nth - before) {
                if !process.write(at + o as u64, &d[o..o + self.search.len()]) {
                    self.status = msg!("can't write to the memory.");
                    return true;
                }
                hits.push((at + o as u64).wrapping_sub(m.base));
            }
            if nth > 0 && !hits.is_empty() {
                break;
            }
            *already |= last && hits.is_empty() && !binary::find_pattern(&d, &self.done, 1).is_empty();
        }
        false
    }
}

impl Engine<'_> {
    pub(super) fn loader(&mut self, m: &Loader) -> bool {
        let Some(p) = self.locate(&m.target, true) else { return false };
        let mut patches = vec![];
        for (i, entry) in m.entries.iter().enumerate() {
            let label = msg!("Patch #{1}: ", i + 1);
            let search =
                if entry.use_address && entry.search.is_empty() { Some(Pattern::default()) } else { Pattern::parse(&entry.search) };
            let (Some(mut search), Some(mut replace)) = (search, Pattern::parse(&entry.replace)) else {
                return self.fail(label + &msg!("invalid."));
            };
            if entry.use_address {
                // l'adresse désigne le premier octet : ne rien retirer au début
                let len = search.len().max(replace.len());
                search.pad(len);
                replace.pad(len);
            } else {
                binary::normalize_patterns(&mut search, &mut replace)
            }
            let done = search.replaced(&replace);
            patches.push(MemoryPatch { entry, label, search, replace, done, status: String::new(), ok: false });
        }
        if self.opt.simulate {
            self.actions.push(if patches.is_empty() {
                msg!("Start: {1}", p.display())
            } else {
                msg!("Start: {1}, then change its memory ({2} patch(es), not checked)", p.display(), patches.len())
            });
            self.set_last(&p);
            return true;
        }
        let name = paths::file_name(&p);
        let what = Launch { path: &p, parameters: &self.expand(&m.parameters), extra: &self.opt.arguments, wait: m.wait };
        let mut process = match self.host.launch(&what) {
            Ok(process) => process,
            Err(e) => return self.fail(msg!("Can't start {1}: {2}", name, e)),
        };
        self.set_last(&p);
        self.good(msg!("Started: {1}", name));

        let end = Instant::now() + Duration::from_secs(m.timeout.into());
        let mut alive = true;
        while alive {
            let start = Instant::now();
            let last = start >= end || self.cancelled();
            let modules = process.modules();
            for x in patches.iter_mut().filter(|x| !x.ok) {
                x.attempt(&mut *process, &modules, &self.expand(&x.entry.library), last);
                if x.ok {
                    self.good(format!("{}{}", x.label, x.status))
                }
            }
            if last || patches.iter().all(|x| x.ok) {
                break;
            }
            // Au plus un cinquième du temps à chercher : le programme doit avancer.
            alive = process.step((start.elapsed().as_millis() as u64 * 4).clamp(10, 1000));
        }
        let mut ok = alive;
        if alive {
            for x in patches.iter().filter(|x| !x.ok) {
                ok = self.fail(format!("{}{}", x.label, x.status))
            }
            process.release()
        } else {
            self.fail(msg!("The program ended before it was patched."));
        }
        if m.wait {
            process.wait()
        }
        ok
    }
}
