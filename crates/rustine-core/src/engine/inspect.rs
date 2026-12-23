//! Simulation, et inspection : le patch est-il déjà appliqué ?
//!
//! Le script est simulé à partir des fichiers d'origine (sauvegardes, note des ajouts), puis son résultat est comparé
//! au disque. À défaut de sauvegardes, il est simulé sur les fichiers actuels.

use super::*;
use crate::host::{Launch, LiveProcess, SystemVersion};
use crate::regfile::{RegOp, RegValue};
use std::cell::Cell;

const INSPECT_LIMIT: u64 = 1 << 30;

/// Aucune trace, et toute question reste sans réponse.
struct QuietHost<'a> {
    host: &'a dyn Host,
    asked: Cell<bool>,
}
impl QuietHost<'_> {
    fn refuse(&self) -> Option<String> {
        self.asked.set(true);
        None
    }
}
impl Host for QuietHost<'_> {
    fn log(&self, _: Level, _: &str) {}
    fn pick_file(&self, _: &str) -> Option<String> {
        self.refuse()
    }
    fn pick_save(&self, _: &str) -> Option<String> {
        self.refuse()
    }
    fn pick_folder(&self, _: &str) -> Option<String> {
        self.refuse()
    }
    fn input(&self, _: &str) -> Option<String> {
        self.refuse()
    }
    fn confirm_overwrite(&self, _: &str) -> bool {
        self.refuse().is_some()
    }
    fn env(&self, name: &str) -> Option<String> {
        self.host.env(name)
    }
    fn known_folder(&self, f: KnownFolder) -> Option<PathBuf> {
        self.host.known_folder(f)
    }
    fn recall(&self, patch: &str) -> Option<String> {
        self.host.recall(patch)
    }
    fn registry(&self) -> bool {
        self.host.registry()
    }
    fn reg_key_exists(&self, key: &str, reg64: bool) -> bool {
        self.host.reg_key_exists(key, reg64)
    }
    fn reg_read(&self, key: &str, name: &str, reg64: bool) -> Option<RegValue> {
        self.host.reg_read(key, name, reg64)
    }
    fn read_times(&self, p: &Path) -> Result<FileTimes, String> {
        self.host.read_times(p)
    }
    fn windows_version(&self) -> Option<SystemVersion> {
        self.host.windows_version()
    }
    // Jamais appelées par une simulation.
    fn reg_apply(&self, _: &RegOp, _: bool) -> Result<(), String> {
        Err(String::new())
    }
    fn set_attributes(&self, _: &Path, _: &FileAttributes) -> Result<(), String> {
        Err(String::new())
    }
    fn execute(&self, _: &Path, _: &str, _: bool) -> Result<(), String> {
        Err(String::new())
    }
    fn replace_file(&self, _: &Path, _: &Path, _: bool) -> Result<(), String> {
        Err(String::new())
    }
    fn write_times(&self, _: &Path, _: &FileTimes, _: [bool; 3]) -> Result<(), String> {
        Err(String::new())
    }
    fn launch(&self, _: &Launch) -> Result<Box<dyn LiveProcess>, String> {
        Err(String::new())
    }
}

impl<'a> Engine<'a> {
    // ---------------------------------------------------------------- le disque, vu par les modules

    pub(super) fn overlay(&mut self, p: &Path) -> Option<Virtual> {
        if self.originals {
            self.find_origin(p) // à la première lecture seulement
        }
        if self.virtuals.is_empty() { None } else { self.virtuals.get(&key_of(p)).cloned() }
    }
    fn is_virtual_folder(&self, p: &Path) -> bool {
        !self.virtual_folders.is_empty() && self.virtual_folders.contains_key(&key_of(p))
    }
    pub(super) fn exists(&mut self, p: &Path) -> bool {
        self.overlay(p).map_or_else(|| p.exists() || self.is_virtual_folder(p), |v| v.present)
    }
    pub(super) fn is_file(&mut self, p: &Path) -> bool {
        self.overlay(p).map_or_else(|| p.is_file(), |v| v.present)
    }
    pub(super) fn is_folder(&self, p: &Path) -> bool {
        p.is_dir() || self.is_virtual_folder(p)
    }
    pub(super) fn read(&mut self, p: &Path) -> Option<Shared> {
        match self.overlay(p) {
            None => self.load(p),
            Some(v) if !v.present => None,
            Some(Virtual { source: Some(s), .. }) => self.load(&s),
            Some(v) => Some(v.data),
        }
    }
    fn load(&mut self, p: &Path) -> Option<Shared> {
        if self.inspecting {
            self.inspected += p.metadata().map_or(0, |m| m.len());
            self.abandoned |= self.inspected > INSPECT_LIMIT;
            if self.abandoned {
                return None;
            }
        }
        payload::read_file(p).map(Rc::new)
    }

    // ---------------------------------------------------------------- simulation

    /// Faux, avec un message : accès refusé.
    pub(super) fn pretend(&mut self, v: Virtual) -> bool {
        let mut dir = paths::parent(&paths::canonical_or(&v.path));
        while paths::has_relative_part(&dir) && !dir.exists() {
            dir.pop();
        }
        if !dir.is_dir() {
            return self.fail(msg!("Not a folder: {1}", dir.display()));
        }
        if !self.opt.assume_writable && !self.host.can_write_in(&dir) {
            return self.fail(msg!("No write access in {1}", dir.display()));
        }
        self.virtuals.insert(key_of(&v.path), v);
        true
    }
    pub(super) fn pretend_missing(&mut self, p: &Path) -> bool {
        self.pretend(Virtual { path: p.into(), ..Default::default() })
    }

    pub(super) fn report(&mut self) {
        let (mut added, mut modified, mut deleted, mut backups) = (vec![], vec![], vec![], 0);
        for v in self.virtuals.values().cloned().collect::<Vec<_>>() {
            let before = v.path.is_file();
            let name = v.path.display();
            if v.backup {
                backups += usize::from(v.present);
                continue;
            }
            if !v.present {
                if before {
                    deleted.push(msg!("Deleted: {1}", name))
                }
                continue;
            }
            let now = self.read(&v.path);
            let len = now.as_ref().map_or(0, |d| d.len());
            let size = msg!("{1} bytes", len);
            if !before {
                added.push(msg!("Added: {1} ({2})", name, size));
                continue;
            }
            let old = payload::read_file(&v.path);
            if old.as_ref() != now.as_deref() {
                let was = old.filter(|o| now.is_some() && o.len() != len).map_or(String::new(), |o| format!("{} -> ", o.len()));
                modified.push(msg!("Modified: {1} ({2}{3})", name, was, size))
            }
        }
        self.info(msg!("[Changes]"));
        let folders = self.virtual_folders.values().map(|p| msg!("New folder: {1}", p.display()));
        let lines: Vec<String> =
            [&added, &modified, &deleted].into_iter().flatten().cloned().chain(folders).chain(self.actions.clone()).collect();
        lines.iter().for_each(|l| self.good(l));
        self.info(if lines.is_empty() {
            msg!("Nothing would change.")
        } else {
            msg!("{1} added, {2} modified, {3} deleted, {4} new backup(s) *.bak", added.len(), modified.len(), deleted.len(), backups)
        });
        self.info(msg!("This was a simulation: nothing was written."));
    }

    // ---------------------------------------------------------------- inspection

    fn find_origin(&mut self, p: &Path) {
        let key = key_of(p);
        if !self.visited.insert(key.clone()) {
            return;
        }
        let file = paths::canonical_or(p);
        let source = self.latest_backup(&file);
        if source.is_none() && !self.noted(&file, false) && !self.exports.contains(&file) {
            return; // jamais touché
        }
        let v = Virtual { path: file, present: source.is_some(), source, ..Default::default() };
        self.origins.insert(key.clone(), v.clone());
        self.virtuals.insert(key, v);
    }

    /// Peut-être déjà déplacé : l'original serait à l'arrivée.
    pub(super) fn assume_moved(&mut self, from: &Path, to: &Path) {
        let (a, b) = (key_of(from), key_of(to));
        let gone = !self.is_file(from) && !from.exists() && self.is_file(to);
        if !gone || self.overlay(to).is_some() || (self.overlay(from).is_some() && self.origins.get(&a).is_none_or(|o| o.present)) {
            return;
        }
        let (from, to) = (paths::canonical_or(from), paths::canonical_or(to));
        let original = Virtual { path: from, present: true, source: Some(to.clone()), ..Default::default() };
        let arrival = Virtual { path: to, ..Default::default() };
        for (key, v) in [(a, original), (b, arrival)] {
            self.origins.insert(key.clone(), v.clone());
            self.virtuals.insert(key.clone(), v);
            self.assumed.insert(key);
        }
    }

    /// Le patch est-il déjà appliqué ? N'écrit rien, ne lance rien, ne pose aucune question.
    pub fn inspect(&self) -> PatchState {
        self.inspect_with(None)
    }

    /// `answers` : à la place de la mémoire.
    pub(super) fn inspect_with(&self, answers: Option<&Answers>) -> PatchState {
        let mut state = PatchState::Unknown;
        for originals in [true, false] {
            let quiet = QuietHost { host: self.host, asked: Cell::new(false) };
            let opt = RunOptions { simulate: true, assume_writable: true, skip_applied: false, ..self.opt.clone() };
            let mut e = Engine::new(&quiet, self.project, opt);
            e.identity = self.identity.clone();
            (e.inspecting, e.originals) = (true, originals);
            e.installs = answers.map(|given| {
                if given.is_empty() {
                    return vec![];
                }
                // Les réponses déjà données désignent peut-être une installation connue.
                let mut known = self.load_installs();
                known.retain(|i| given.iter().all(|(q, p)| i.get(q) == Some(p)));
                if known.is_empty() { vec![given.clone()] } else { known }
            });
            let ok = e.run();
            let found = if quiet.asked.get() || self.cancelled() { PatchState::Unknown } else { e.verdict(ok) };
            if found == PatchState::Applied {
                return found;
            }
            if originals {
                state = found
            }
        }
        state
    }

    fn verdict(&mut self, ok: bool) -> PatchState {
        self.originals = false; // plus de nouvelles origines : on compare
        let (mut proofs, mut pending, mut changed) = (0, self.registry_pending, 0);
        for (key, v) in self.virtuals.clone() {
            if v.backup {
                continue;
            }
            let after = self.read(&v.path);
            let now = if v.path.is_file() { self.load(&v.path) } else { None };
            let before = match self.origins.get(&key).cloned() {
                None => now.clone(),
                Some(o) => o.source.filter(|_| o.present).and_then(|s| self.load(&s)),
            };
            if after == before {
                continue; // le script n'y change rien
            }
            if now == after {
                proofs += usize::from(!self.assumed.contains(&key))
            } else if now == before {
                pending += 1
            } else {
                changed += 1
            }
        }
        if self.abandoned {
            return PatchState::Unknown;
        }
        match (ok && pending == 0, changed, proofs) {
            (true, 0, n) if n > 0 || self.already > 0 => PatchState::Applied,
            (_, _, 0) => PatchState::Unknown,
            (true, ..) => PatchState::Changed,
            _ => PatchState::Partial,
        }
    }
}
