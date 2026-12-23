//! Le système réel, complété par une interface : fenêtre, console ou studio.

use crate::{memory, system};
use rustine_core::host::*;
use rustine_core::model::{FileAttributes, KnownFolder};
use rustine_core::regfile::{RegOp, RegValue};
use std::path::{Path, PathBuf};

/// Ce que l'utilisateur voit et répond. Par défaut, personne ne répond.
pub trait Interface {
    fn log(&self, level: Level, text: &str);
    fn progress(&self, _fraction: f64, _operation: &str) {}
    fn pick_file(&self, _name: &str) -> Option<String> {
        None
    }
    fn pick_save(&self, _name: &str) -> Option<String> {
        None
    }
    fn pick_folder(&self, _title: &str) -> Option<String> {
        None
    }
    fn confirm_overwrite(&self, _path: &str) -> bool {
        false
    }
    fn input(&self, _question: &str) -> Option<String> {
        None
    }
}

pub struct SystemHost<I>(pub I);

impl<I: Interface> Host for SystemHost<I> {
    fn log(&self, level: Level, text: &str) {
        self.0.log(level, text)
    }
    fn progress(&self, fraction: f64, operation: &str) {
        self.0.progress(fraction, operation)
    }
    fn pick_file(&self, name: &str) -> Option<String> {
        self.0.pick_file(name)
    }
    fn pick_save(&self, name: &str) -> Option<String> {
        self.0.pick_save(name)
    }
    fn pick_folder(&self, title: &str) -> Option<String> {
        self.0.pick_folder(title)
    }
    fn confirm_overwrite(&self, path: &str) -> bool {
        self.0.confirm_overwrite(path)
    }
    fn input(&self, question: &str) -> Option<String> {
        self.0.input(question)
    }

    fn recall(&self, patch: &str) -> Option<String> {
        memory::recall(patch)
    }
    fn remember(&self, patch: &str, text: &str) {
        memory::remember(patch, text)
    }
    fn env(&self, name: &str) -> Option<String> {
        system::env(name)
    }
    fn known_folder(&self, folder: KnownFolder) -> Option<PathBuf> {
        system::known_folder(folder)
    }
    fn registry(&self) -> bool {
        cfg!(windows)
    }
    fn reg_key_exists(&self, key: &str, reg64: bool) -> bool {
        system::reg_key_exists(key, reg64)
    }
    fn reg_read(&self, key: &str, name: &str, reg64: bool) -> Option<RegValue> {
        system::reg_read(key, name, reg64)
    }
    fn reg_apply(&self, op: &RegOp, reg64: bool) -> Result<(), String> {
        system::reg_apply(op, reg64)
    }
    fn set_attributes(&self, p: &Path, a: &FileAttributes) -> Result<(), String> {
        system::set_attributes(p, a)
    }
    fn adopt(&self, p: &Path) {
        system::adopt(p)
    }
    fn can_write_in(&self, dir: &Path) -> bool {
        system::can_write_in(dir)
    }
    fn execute(&self, p: &Path, parameters: &str, wait: bool) -> Result<(), String> {
        system::execute(p, parameters, wait)
    }
    fn replace_file(&self, source: &Path, target: &Path, used: bool) -> Result<(), String> {
        system::replace_file(source, target, used)
    }
    fn read_times(&self, p: &Path) -> Result<FileTimes, String> {
        system::read_times(p)
    }
    fn write_times(&self, p: &Path, t: &FileTimes, which: [bool; 3]) -> Result<(), String> {
        system::write_times(p, t, which)
    }
    fn windows_version(&self) -> Option<SystemVersion> {
        system::windows_version()
    }
    fn launch(&self, what: &Launch) -> Result<Box<dyn LiveProcess>, String> {
        system::launch(what)
    }
}
