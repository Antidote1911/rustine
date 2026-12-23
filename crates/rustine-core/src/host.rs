//! Tout ce qui dépend du système ou de l'utilisateur.

use crate::model::{FileAttributes, KnownFolder};
use crate::regfile::{RegOp, RegValue};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Good,
    Bad,
}

/// Unités du système.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FileTimes {
    pub created: i64,
    pub accessed: i64,
    pub modified: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SystemVersion {
    pub major: u32,
    pub minor: u32,
    pub build: u32,
    pub server: bool,
    pub arm64: bool,
}

#[derive(Clone, Debug)]
pub struct Loaded {
    /// Nom du fichier.
    pub name: String,
    pub main: bool,
    pub base: u64,
    /// Mémoire lisible, dans l'ordre : adresse, taille.
    pub regions: Vec<(u64, u64)>,
}

/// Programme lancé par [Loader]. Arrêté entre deux appels de `step`.
pub trait LiveProcess {
    fn modules(&mut self) -> Vec<Loaded>;
    /// Remplit `out` ; faux : mémoire illisible.
    fn read(&mut self, at: u64, out: &mut [u8]) -> bool;
    fn write(&mut self, at: u64, data: &[u8]) -> bool;
    /// Le laisse tourner un moment ; faux : terminé.
    fn step(&mut self, ms: u64) -> bool;
    /// Le laisse continuer seul.
    fn release(&mut self);
    /// Après `release` : attend sa fin.
    fn wait(&mut self);
}

/// Ce qu'il faut pour démarrer le programme de [Loader].
pub struct Launch<'a> {
    pub path: &'a Path,
    pub parameters: &'a str,
    /// Arguments ajoutés tels quels.
    pub extra: &'a [String],
    /// Il sera attendu, donc reste attaché au terminal.
    pub wait: bool,
}

pub trait Host {
    fn log(&self, level: Level, text: &str);
    /// Avancement de 0 à 1 et opération en cours ; une boucle peut le faire reculer.
    fn progress(&self, _fraction: f64, _operation: &str) {}

    // Questions à l'utilisateur ; None / faux : refus, ou mode silencieux.
    fn pick_file(&self, name: &str) -> Option<String>;
    fn pick_save(&self, name: &str) -> Option<String>;
    fn pick_folder(&self, title: &str) -> Option<String>;
    fn confirm_overwrite(&self, path: &str) -> bool;
    fn input(&self, question: &str) -> Option<String>;

    /// Mémoire de ce patch entre deux exécutions : où il a été installé. `patch` l'identifie.
    fn recall(&self, _patch: &str) -> Option<String> {
        None
    }
    /// Un texte vide efface.
    fn remember(&self, _patch: &str, _text: &str) {}

    fn env(&self, name: &str) -> Option<String>;
    fn known_folder(&self, folder: KnownFolder) -> Option<PathBuf>;
    fn registry(&self) -> bool;
    fn reg_key_exists(&self, key: &str, reg64: bool) -> bool;
    fn reg_read(&self, key: &str, name: &str, reg64: bool) -> Option<RegValue>;
    fn reg_apply(&self, op: &RegOp, reg64: bool) -> Result<(), String>;
    fn set_attributes(&self, p: &Path, a: &FileAttributes) -> Result<(), String>;
    /// Un élément que le moteur vient de créer : lancé en root, il revient au propriétaire de son dossier.
    fn adopt(&self, _p: &Path) {}
    /// Pour la simulation ; ne crée rien.
    fn can_write_in(&self, _dir: &Path) -> bool {
        true
    }
    fn execute(&self, p: &Path, parameters: &str, wait: bool) -> Result<(), String>;
    /// Remplace `target` par `source` en gardant ses droits. `used` : même si le fichier est en cours d'utilisation.
    fn replace_file(&self, source: &Path, target: &Path, used: bool) -> Result<(), String>;
    fn read_times(&self, p: &Path) -> Result<FileTimes, String>;
    /// `which` : création, accès, modification.
    fn write_times(&self, p: &Path, t: &FileTimes, which: [bool; 3]) -> Result<(), String>;
    /// `None` : pas Windows.
    fn windows_version(&self) -> Option<SystemVersion>;
    /// Démarre un programme, arrêté juste avant sa première instruction (bibliothèques chargées) si possible.
    fn launch(&self, what: &Launch) -> Result<Box<dyn LiveProcess>, String>;
}
