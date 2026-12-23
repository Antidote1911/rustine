//! Mémoire des patchs : un petit fichier texte par patch, dans les données de l'utilisateur. La même que celle de Nopi.

use crate::system;
use rustine_core::model::KnownFolder;
use rustine_core::paths;
use std::fs;
use std::path::PathBuf;

fn place(patch: &str) -> Option<PathBuf> {
    Some(system::known_folder(KnownFolder::Data)?.join("nopi").join("patches").join(format!("{patch}.txt")))
}

pub fn recall(patch: &str) -> Option<String> {
    let p = place(patch)?;
    let m = fs::metadata(&p).ok().filter(|m| m.is_file() && m.len() <= 1 << 20)?;
    let mut data = Vec::with_capacity(m.len() as usize);
    std::io::Read::read_to_end(&mut fs::File::open(p).ok()?, &mut data).ok()?;
    Some(String::from_utf8_lossy(&data).into_owned())
}

/// Au mieux : sans mémoire, la restauration repose la question.
pub fn remember(patch: &str, text: &str) {
    let Some(p) = place(patch) else { return };
    if text.is_empty() {
        let _ = fs::remove_file(&p);
        // Seulement s'ils sont vides.
        p.ancestors().skip(1).take(2).for_each(|d| drop(fs::remove_dir(d)));
        return;
    }
    let dir = paths::parent(&p);
    let missing: Vec<_> = dir.ancestors().take_while(|d| !d.exists()).collect();
    let _ = fs::create_dir_all(&dir);
    missing.iter().rev().for_each(|d| system::adopt(d));
    let tmp = paths::appended(&p, ".tmp");
    let _ = fs::remove_file(&tmp);
    if fs::write(&tmp, text).and_then(|()| fs::rename(&tmp, &p)).is_ok() { system::adopt(&p) } else { drop(fs::remove_file(&tmp)) }
}
