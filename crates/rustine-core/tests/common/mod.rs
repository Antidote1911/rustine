#![allow(dead_code)]
//! Système simulé et raccourcis des tests du moteur.

use rustine_core::engine::{Engine, RunOptions};
use rustine_core::host::*;
use rustine_core::model::*;
use rustine_core::regfile::{RegOp, RegValue};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct FakeHost {
    pub logs: RefCell<String>,
    pub answer: RefCell<String>,
    pub export: RefCell<String>,
    pub reg: RefCell<BTreeMap<String, RegValue>>,
    pub applied: RefCell<Vec<RegOp>>,
    pub executed: Cell<usize>,
    pub attributed: Cell<usize>,
    /// Dossier où la simulation ne peut pas écrire.
    pub locked: RefCell<String>,
    pub memory: RefCell<BTreeMap<String, String>>,
    pub folder_questions: Cell<usize>,
    pub folders: RefCell<Vec<(KnownFolder, PathBuf)>>,
    pub overwrite: Cell<bool>,
    pub overwrite_questions: Cell<usize>,
    /// Échoue une fois arrivé à 0.
    pub replaces_left: Cell<i32>,
    /// Annule après tant de lignes de journal.
    pub cancel: RefCell<Option<(usize, Arc<AtomicBool>)>>,
    pub times: RefCell<BTreeMap<String, FileTimes>>,
    pub version: Cell<Option<SystemVersion>>,
    pub process: RefCell<Option<Box<dyn LiveProcess>>>,
    pub steps: RefCell<Vec<(f64, String)>>,
}
impl Default for FakeHost {
    fn default() -> Self {
        Self {
            logs: Default::default(),
            answer: Default::default(),
            export: Default::default(),
            reg: Default::default(),
            applied: Default::default(),
            executed: Default::default(),
            attributed: Default::default(),
            locked: Default::default(),
            memory: Default::default(),
            folder_questions: Default::default(),
            folders: Default::default(),
            overwrite: Default::default(),
            overwrite_questions: Default::default(),
            replaces_left: Cell::new(-1),
            cancel: Default::default(),
            times: Default::default(),
            version: Default::default(),
            process: Default::default(),
            steps: Default::default(),
        }
    }
}
fn some(s: &RefCell<String>) -> Option<String> {
    Some(s.borrow().clone()).filter(|s| !s.is_empty())
}
fn count(c: &Cell<usize>) {
    c.set(c.get() + 1)
}
impl FakeHost {
    pub fn saw(&self, s: &str) -> bool {
        self.logs.borrow().contains(s)
    }
    pub fn answers(&self, p: impl AsRef<Path>) {
        *self.answer.borrow_mut() = p.as_ref().to_string_lossy().into_owned()
    }
    pub fn silent(&self) {
        self.answer.borrow_mut().clear()
    }
    pub fn clear(&self) {
        self.logs.borrow_mut().clear()
    }
}
impl Host for FakeHost {
    fn log(&self, _: Level, t: &str) {
        *self.logs.borrow_mut() += &format!("{t}\n");
        if let Some((left, flag)) = &mut *self.cancel.borrow_mut() {
            *left = left.saturating_sub(1);
            if *left == 0 {
                flag.store(true, Ordering::Relaxed)
            }
        }
    }
    fn progress(&self, f: f64, what: &str) {
        self.steps.borrow_mut().push((f, what.into()))
    }
    fn pick_file(&self, _: &str) -> Option<String> {
        some(&self.answer)
    }
    fn pick_save(&self, _: &str) -> Option<String> {
        some(&self.export)
    }
    fn pick_folder(&self, _: &str) -> Option<String> {
        count(&self.folder_questions);
        some(&self.answer)
    }
    fn confirm_overwrite(&self, _: &str) -> bool {
        count(&self.overwrite_questions);
        self.overwrite.get()
    }
    fn input(&self, _: &str) -> Option<String> {
        some(&self.answer)
    }
    fn recall(&self, p: &str) -> Option<String> {
        self.memory.borrow().get(p).cloned()
    }
    fn remember(&self, p: &str, t: &str) {
        let mut m = self.memory.borrow_mut();
        if t.is_empty() {
            m.remove(p)
        } else {
            m.insert(p.into(), t.into())
        };
    }
    fn env(&self, n: &str) -> Option<String> {
        (n == "VAR").then(|| "value".into())
    }
    fn known_folder(&self, f: KnownFolder) -> Option<PathBuf> {
        self.folders.borrow().iter().find(|x| x.0 == f).map(|x| x.1.clone())
    }
    fn registry(&self) -> bool {
        true
    }
    fn reg_key_exists(&self, k: &str, _: bool) -> bool {
        k == r"HKLM\K"
    }
    fn reg_read(&self, k: &str, n: &str, _: bool) -> Option<RegValue> {
        self.reg.borrow().get(&format!("{k}|{n}")).cloned()
    }
    fn reg_apply(&self, op: &RegOp, _: bool) -> Result<(), String> {
        self.applied.borrow_mut().push(op.clone());
        Ok(())
    }
    fn set_attributes(&self, _: &Path, _: &FileAttributes) -> Result<(), String> {
        count(&self.attributed);
        Ok(())
    }
    fn can_write_in(&self, p: &Path) -> bool {
        let locked = self.locked.borrow();
        locked.is_empty() || !p.ends_with(&*locked)
    }
    fn execute(&self, _: &Path, _: &str, _: bool) -> Result<(), String> {
        count(&self.executed);
        Ok(())
    }
    fn replace_file(&self, a: &Path, b: &Path, _: bool) -> Result<(), String> {
        let left = self.replaces_left.get();
        if left >= 0 {
            self.replaces_left.set(left - 1);
            if left == 0 {
                return Err(String::new());
            }
        }
        std::fs::rename(a, b).map_err(|e| e.to_string())
    }
    fn read_times(&self, p: &Path) -> Result<FileTimes, String> {
        Ok(self.times.borrow().get(&*p.file_name().unwrap().to_string_lossy()).copied().unwrap_or_default())
    }
    fn write_times(&self, p: &Path, t: &FileTimes, which: [bool; 3]) -> Result<(), String> {
        let mut all = self.times.borrow_mut();
        let x = all.entry(p.file_name().unwrap().to_string_lossy().into_owned()).or_default();
        for (on, to, from) in
            [(which[0], &mut x.created, t.created), (which[1], &mut x.accessed, t.accessed), (which[2], &mut x.modified, t.modified)]
        {
            if on {
                *to = from
            }
        }
        Ok(())
    }
    fn windows_version(&self) -> Option<SystemVersion> {
        self.version.get()
    }
    fn launch(&self, _: &Launch) -> Result<Box<dyn LiveProcess>, String> {
        self.process.borrow_mut().take().ok_or_else(String::new)
    }
}

pub fn options(dir: &Path) -> RunOptions {
    RunOptions { base_dir: dir.into(), cmd_var: "cmd".into(), ..Default::default() }
}
pub fn project(m: &[Module]) -> Project {
    Project { modules: m.to_vec(), ..Default::default() }
}
pub fn run(h: &FakeHost, dir: &Path, m: &[Module]) -> bool {
    Engine::new(h, &project(m), options(dir)).run()
}
pub fn restore(h: &FakeHost, dir: &Path, m: &[Module]) -> bool {
    Engine::new(h, &project(m), options(dir)).restore()
}
macro_rules! modules {
    ($($m:expr),* $(,)?) => { vec![$(rustine_core::model::Module::from($m.clone())),*] };
}

/// Dossier de travail, effacé à la fin.
pub struct Dir(pub tempfile::TempDir, pub PathBuf);
impl Dir {
    pub fn new() -> Self {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().canonicalize().unwrap();
        Self(t, p)
    }
    pub fn path(&self) -> &Path {
        &self.1
    }
    pub fn at(&self, n: &str) -> PathBuf {
        self.1.join(n)
    }
    pub fn put(&self, n: &str, b: &[u8]) {
        let p = self.at(n);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b).unwrap()
    }
    pub fn mkdir(&self, n: &str) {
        std::fs::create_dir_all(self.at(n)).unwrap()
    }
    pub fn get(&self, n: &str) -> Vec<u8> {
        std::fs::read(self.at(n)).unwrap_or_else(|e| panic!("{n} : {e}"))
    }
    pub fn there(&self, n: &str) -> bool {
        self.at(n).exists()
    }
    pub fn wipe(&self) {
        for e in std::fs::read_dir(&self.1).unwrap().flatten() {
            if e.file_type().unwrap().is_dir() { std::fs::remove_dir_all(e.path()) } else { std::fs::remove_file(e.path()) }.unwrap()
        }
    }
    /// Chemins (dossiers : « / » final), contenus, dates et droits.
    pub fn tree(&self) -> BTreeMap<String, (Vec<u8>, Option<std::time::SystemTime>, bool)> {
        let mut out = BTreeMap::new();
        let mut todo = vec![self.1.clone()];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let (p, m) = (e.path(), e.metadata().unwrap());
                let name = p.to_str().unwrap().to_string();
                if m.is_dir() {
                    out.insert(name + "/", (vec![], None, false));
                    todo.push(p)
                } else {
                    out.insert(name, (std::fs::read(&p).unwrap(), m.modified().ok(), m.permissions().readonly()));
                }
            }
        }
        out
    }
    pub fn contents(&self) -> BTreeMap<String, Vec<u8>> {
        self.tree().into_iter().map(|(k, v)| (k, v.0)).collect()
    }
}

pub fn byte(target: &str, from: u8, to: u8) -> OffsetPatch {
    OffsetPatch { target: target.into(), entries: vec![OffsetEntry { offset: 0, old_byte: from, new_byte: to }], ..Default::default() }
}
pub fn file(path: &str, rule: IfExists, data: &[u8]) -> AttachedFile {
    AttachedFile { path: path.into(), data: data.to_vec(), if_exists: rule, ..Default::default() }
}
pub fn beside(path: &str, to: Destination, base: &str) -> AttachedFile {
    AttachedFile { to, base: base.into(), ..file(path, IfExists::Ask, &[7]) }
}
pub fn moving(a: &str, b: &str, overwrite: bool) -> MoveFile {
    MoveFile { source: a.into(), destination: b.into(), overwrite }
}
pub fn deleting(a: &str) -> DeleteFile {
    DeleteFile { target: a.into() }
}
pub fn event(when: EventWhen, stop: bool, steps: u32, backward: bool) -> Event {
    Event { when, stop, steps, backward }
}
pub fn finding(folder: &str, name: &str, variable: &str, subfolders: bool) -> FindNextFile {
    FindNextFile { folder: folder.into(), name: name.into(), variable: variable.into(), subfolders }
}
pub fn snr(target: &str, entries: &[(&str, &str, u32)]) -> SnrPatch {
    let entry = |e: &(&str, &str, u32)| SnrEntry { search: e.0.into(), replace: e.1.into(), nth: e.2, comment: String::new() };
    SnrPatch { target: target.into(), entries: entries.iter().map(entry).collect(), ..Default::default() }
}
pub fn text_patch(target: &str, entries: &[(&str, &str)]) -> TextPatch {
    let entry = |e: &(&str, &str)| TextEntry { find: e.0.into(), replace: e.1.into(), ..Default::default() };
    TextPatch { target: target.into(), entries: entries.iter().map(entry).collect(), ..Default::default() }
}
pub fn in_folder(path: &str) -> FolderEntry {
    FolderEntry { path: path.into(), ..Default::default() }
}
pub fn sz(s: &str) -> RegValue {
    RegValue { kind: 1, data: rustine_core::binary::wide(s) }
}
