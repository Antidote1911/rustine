//! Réglages du studio, gardés en JSON, et dossiers de travail.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Projets récents gardés.
const RECENT: usize = 10;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub french: bool,
    pub light: bool,
    /// Accueil au démarrage.
    pub welcome: bool,
    pub author: String,
    pub url: String,
    pub recent: Vec<PathBuf>,
    /// Dernier dossier visité, par usage.
    pub dirs: BTreeMap<String, PathBuf>,
    /// Raccourcis modifiés, par action.
    pub keys: BTreeMap<String, String>,
    pub linux: bool,
    pub windows: bool,
    pub run_after: bool,
    pub protect: bool,
    pub pack: bool,
    pub packer: String,
    pub last_patch: Option<PathBuf>,
    pub grid: bool,
    pub volume: u32,
    pub compare_rules: bool,
    pub compare_memory: bool,
    pub compare_calls: bool,
    pub compare_conditional: bool,
    pub compare_length: usize,
    pub occurrence_file: String,
    pub fonts: Vec<PathBuf>,
    pub favorites: Vec<String>,
    pub categories: BTreeMap<String, String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            french: system_is_french(),
            light: false,
            welcome: true,
            author: String::new(),
            url: String::new(),
            recent: vec![],
            dirs: BTreeMap::new(),
            keys: BTreeMap::new(),
            linux: true,
            windows: true,
            run_after: false,
            protect: false,
            pack: false,
            packer: "upx --best --lzma -q %s".into(),
            last_patch: None,
            grid: false,
            volume: 90,
            compare_rules: true,
            compare_memory: true,
            compare_calls: true,
            compare_conditional: true,
            compare_length: 16,
            occurrence_file: String::new(),
            fonts: vec![],
            favorites: vec![],
            categories: BTreeMap::new(),
        }
    }
}

fn system_is_french() -> bool {
    rustine_render::labels::system_language() == rustine_core::messages::Language::French
}

impl Settings {
    pub fn load(p: &Path) -> Self {
        fs::read(p).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
    }
    pub fn save(&self, p: &Path) {
        let _ = fs::create_dir_all(rustine_core::paths::parent(p));
        let _ = crate::build::write_whole(p, &serde_json::to_vec_pretty(self).expect("réglages en JSON"), false);
    }
    pub fn dir(&self, key: &str) -> Option<&PathBuf> {
        self.dirs.get(key).filter(|d| d.is_dir())
    }
    pub fn remember_dir(&mut self, key: &str, file: &Path) {
        self.dirs.insert(key.into(), rustine_core::paths::parent(file));
    }
    pub fn add_recent(&mut self, p: &Path) {
        self.recent.retain(|r| r != p);
        self.recent.insert(0, p.into());
        self.recent.truncate(RECENT)
    }
}

/// Où le studio range ses fichiers.
#[derive(Clone, Debug)]
pub struct Folders {
    pub config: PathBuf,
    pub data: PathBuf,
}
impl Folders {
    /// Version portable : un fichier `portable.txt` à côté du programme, et tout reste dans `data`.
    fn portable(program: &Path) -> Option<Self> {
        let dir = program.parent()?;
        dir.join("portable.txt").is_file().then(|| Self { config: dir.join("data"), data: dir.join("data") })
    }
    pub fn of_user() -> Self {
        if let Some(f) = std::env::current_exe().ok().and_then(|p| Self::portable(&p)) {
            return f;
        }
        let env = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
        let home = env("HOME").or_else(|| env("USERPROFILE")).unwrap_or_default();
        let pick =
            |xdg: &str, windows: &str, rest: &str| env(xdg).or_else(|| env(windows)).unwrap_or_else(|| home.join(rest)).join("rustine");
        Self { config: pick("XDG_CONFIG_HOME", "APPDATA", ".config"), data: pick("XDG_DATA_HOME", "LOCALAPPDATA", ".local/share") }
    }
    pub fn settings(&self) -> PathBuf {
        self.config.join("settings.json")
    }
    pub fn recovery(&self) -> PathBuf {
        self.data.join("unsaved.rustine")
    }
    pub fn skins(&self) -> PathBuf {
        self.data.join("skins")
    }
    /// Anciennes versions d'un projet.
    pub fn versions(&self, project: &Path) -> PathBuf {
        use sha2::{Digest, Sha256};
        let whole = std::path::absolute(project).unwrap_or(project.into());
        let id: String = Sha256::digest(whole.as_os_str().as_encoded_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        self.data.join("versions").join(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_copy_keeps_everything_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("rustine.exe");
        assert!(Folders::portable(&program).is_none());
        std::fs::write(dir.path().join("portable.txt"), "").unwrap();
        let f = Folders::portable(&program).unwrap();
        assert!(f.settings().starts_with(dir.path()) && f.recovery().starts_with(dir.path()))
    }
}
