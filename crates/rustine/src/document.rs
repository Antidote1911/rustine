//! Le projet ouvert : historique, enregistrement, versions précédentes et récupération après une coupure.

use crate::build::write_whole;
use crate::settings::Folders;
use rustine_core::json::{JsonError, project_from_json, project_to_json};
use rustine_core::model::{Module, Project};
use rustine_core::payload::read_file;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MOST_STEPS: usize = 40;
/// Les projets peuvent contenir des images et de la musique.
const MOST_BYTES: usize = 64 << 20;
/// Versions précédentes gardées.
const VERSIONS: usize = 10;

pub struct Document {
    /// À modifier librement, puis `changed`.
    pub project: Project,
    pub path: Option<PathBuf>,
    history: Vec<(Project, usize)>,
    at: usize,
    saved: Option<usize>,
    merge: String,
}

pub fn json_error(e: JsonError) -> String {
    match e {
        JsonError::Syntax(s) => s,
        JsonError::NotAProject => tr!("This is not a .rustine project.\n(Projects of the original dUP 2 are not supported.)").into(),
        JsonError::Newer => tr!("This project was made with a newer version.").into(),
        JsonError::UnknownModule(m) => format!("{}{m}", tr!("Unknown module: ")),
    }
}
pub fn read_project(path: &Path) -> Result<Project, String> {
    let data = read_file(path).ok_or_else(|| format!("{}{}", tr!("Can't access file!\n"), path.display()))?;
    project_from_json(&data).map_err(json_error)
}

/// Poids approché : le reste est négligeable.
fn weight(p: &Project) -> usize {
    let s = &p.info.skin;
    let images = [&s.background, &s.logo_image, &s.image_a, &s.image_b, &s.glyphs, &p.info.icon, &p.info.music];
    let modules = p.modules.iter().map(|m| match m {
        Module::AttachedFile(f) => f.data.len(),
        Module::AttachedFolder(f) => f.files.iter().map(|f| f.data.len()).sum(),
        Module::OffsetPatch(o) => o.entries.len() * 16,
        _ => 256,
    });
    1024 + images.iter().map(|b| b.len()).sum::<usize>()
        + s.extra_layers.iter().map(|l| l.pixels.len()).sum::<usize>()
        + modules.sum::<usize>()
}

impl Document {
    pub fn new(project: Project, path: Option<PathBuf>, dirty: bool) -> Self {
        let first = (project.clone(), weight(&project));
        Self { project, path, history: vec![first], at: 0, saved: (!dirty).then_some(0), merge: String::new() }
    }
    pub fn dirty(&self) -> bool {
        self.saved != Some(self.at)
    }
    pub fn can_undo(&self) -> bool {
        self.at > 0
    }
    pub fn can_redo(&self) -> bool {
        self.at + 1 < self.history.len()
    }

    /// Ajoute une étape si le projet a changé. Même clé que l'étape d'avant : elles n'en font qu'une.
    pub fn changed(&mut self, key: &str) -> bool {
        if self.project == self.history[self.at].0 {
            return false;
        }
        if self.saved.is_some_and(|s| s > self.at) {
            self.saved = None
        }
        self.history.truncate(self.at + 1);
        let step = (self.project.clone(), weight(&self.project));
        if key.is_empty() || self.merge != key || self.saved == Some(self.at) {
            self.history.push(step);
            self.at += 1
        } else {
            self.history[self.at] = step
        }
        self.merge = key.into();
        let mut bytes: usize = self.history.iter().map(|h| h.1).sum();
        while self.at > 1 && (self.at > MOST_STEPS || bytes > MOST_BYTES) {
            bytes -= self.history.remove(0).1;
            self.at -= 1;
            self.saved = self.saved.and_then(|s| s.checked_sub(1))
        }
        true
    }
    /// La prochaine modification fera une nouvelle étape.
    pub fn end_gesture(&mut self) {
        self.merge.clear()
    }
    pub fn undo(&mut self) -> bool {
        self.can_undo() && self.go(self.at - 1)
    }
    pub fn redo(&mut self) -> bool {
        self.can_redo() && self.go(self.at + 1)
    }
    fn go(&mut self, at: usize) -> bool {
        self.at = at;
        self.project = self.history[at].0.clone();
        self.end_gesture();
        true
    }

    /// Enregistre ; le fichier remplacé est d'abord gardé parmi les versions précédentes.
    pub fn save(&mut self, path: &Path, folders: &Folders) -> Result<(), String> {
        let path = std::path::absolute(path).unwrap_or(path.into());
        let data = project_to_json(&self.project);
        let folder = folders.versions(&path);
        if let Some(old) = read_file(&path).filter(|old| *old != data && old.starts_with(b"{")) {
            let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis();
            let kept = fs::create_dir_all(&folder).and_then(|()| write_whole(&folder.join(format!("{now:015}.rustine")), &old, false));
            kept.map_err(|_| tr!("Could not save the previous version."))?
        }
        write_whole(&path, &data, false).map_err(|e| format!("{}\n{e}", tr!("Failed to save project!")))?;
        for (old, _) in versions(&folder).into_iter().skip(VERSIONS) {
            let _ = fs::remove_file(old);
        }
        self.path = Some(path);
        self.saved = Some(self.at);
        self.end_gesture();
        Ok(())
    }

    /// Copie de secours du travail non enregistré, effacée quand elle ne sert plus.
    pub fn update_recovery(&self, folders: &Folders) {
        let file = folders.recovery();
        if self.dirty() {
            let _ = fs::create_dir_all(&folders.data);
            let _ = write_whole(&file, &project_to_json(&self.project), false);
        } else {
            let _ = fs::remove_file(file);
        }
    }
}

/// Versions gardées dans ce dossier et leur date, la plus récente d'abord.
pub fn versions(folder: &Path) -> Vec<(PathBuf, SystemTime)> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path());
    let dated = |p: PathBuf| {
        let millis = p.file_stem()?.to_str()?.parse().ok()?;
        let named = rustine_core::json::is_project_file(&p);
        named.then(|| (p, SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(millis)))
    };
    let mut out: Vec<_> = files.filter_map(dated).collect();
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out
}
