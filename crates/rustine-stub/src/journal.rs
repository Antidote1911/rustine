//! Le journal d'une exécution, dans un fichier.

use crate::system;
use rustine_core::host::Level;
use rustine_core::model::{KnownFolder, PatchInfo};
use std::path::{Path, PathBuf};

pub fn line(level: Level, text: &str) -> String {
    let heading = text.starts_with('[') || text.starts_with("--- "); // module, résultat
    let prefix = match level {
        _ if heading => "",
        Level::Bad => "  ! ",
        _ => "  ",
    };
    format!("{prefix}{text}")
}

pub fn header(info: &PatchInfo) -> String {
    let title: Vec<&str> = [&*info.application, &*info.caption].into_iter().filter(|s| !s.is_empty()).collect();
    let [y, mo, d, h, mi, s] = system::local_time();
    let version = env!("CARGO_PKG_VERSION");
    format!("{}\n{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02} - {} - Rustine {version}\n\n", title.join(" - "), system::name())
}

pub fn save(p: &Path, text: &str) -> std::io::Result<()> {
    let created = !p.exists();
    if cfg!(windows) { std::fs::write(p, text.replace('\n', "\r\n")) } else { std::fs::write(p, text) }?;
    if created {
        system::adopt(p)
    }
    Ok(())
}

/// Un nom libre dans Documents, sinon dans le dossier personnel, sinon dans `otherwise`.
pub fn place(otherwise: &Path) -> PathBuf {
    let known = [KnownFolder::Documents, KnownFolder::Home].into_iter().filter_map(system::known_folder);
    let dir = known.into_iter().find(|p| p.is_dir()).unwrap_or_else(|| otherwise.into());
    let [y, mo, d, h, mi, s] = system::local_time();
    let name = format!("patch-{y:04}-{mo:02}-{d:02}-{h:02}{mi:02}{s:02}");
    let numbered = (2..100).map(|i| format!("{name}-{i}.log"));
    std::iter::once(format!("{name}.log")).chain(numbered).map(|n| dir.join(n)).find(|p| !p.exists()).unwrap_or_else(|| dir.join(&name))
}
