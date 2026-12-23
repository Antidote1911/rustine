//! Ce dont un patch a besoin autour du moteur ; le studio s'en sert aussi pour simuler.

pub mod host;
pub mod journal;
mod memory;
pub mod results;

#[cfg(unix)]
#[path = "linux/mod.rs"]
pub mod system;
#[cfg(windows)]
#[path = "windows/mod.rs"]
pub mod system;

/// Fin du sélecteur de fichiers.
#[derive(Debug, PartialEq)]
pub enum Choice {
    Chosen(String),
    Cancelled,
    /// Aucun sélecteur n'est installé.
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    File,
    Save,
    Folder,
}
