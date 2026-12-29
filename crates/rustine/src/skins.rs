//! Fichiers d'apparence, et images des modèles.

use crate::build::write_whole;
use rustine_core::json::{is_skin_file, skin_from_json, skin_to_json};
use rustine_core::payload::read_file;
use rustine_core::skin::*;
use std::path::{Path, PathBuf};

pub fn skin_files(folder: &Path) -> Vec<PathBuf> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path());
    let mut out: Vec<_> = files.filter(|p| is_skin_file(p)).collect();
    out.sort();
    out
}
pub fn read_skin(p: &Path) -> Result<Skin, String> {
    let data = read_file(p).ok_or_else(|| format!("{}{}", tr!("Can't access file!\n"), p.display()))?;
    skin_from_json(&data).ok_or(tr!("This is not a Rustine skin.").into())
}
pub fn write_skin(p: &Path, s: &Skin) -> Result<(), String> {
    let made = std::fs::create_dir_all(rustine_core::paths::parent(p));
    made.and_then(|()| write_whole(p, &skin_to_json(s), false)).map_err(|e| e.to_string())
}

/// Un dossier neuf à chaque export pour ne jamais écraser les retouches.
pub fn export_preset_images(parent: &Path) -> Result<PathBuf, String> {
    let mut folder = parent.join("Rustine-skins");
    for n in 2.. {
        match std::fs::create_dir(&folder) {
            Ok(()) => break,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => folder = parent.join(format!("Rustine-skins ({n})")),
            Err(e) => return Err(format!("{}\n{e}", folder.display())),
        }
    }
    for (i, name) in PRESET_NAMES.iter().enumerate() {
        let skin = Skin::preset(i);
        for (part, data) in [("background", skin.background), ("logo", skin.logo_image)] {
            if data.is_empty() {
                continue;
            }
            let path = folder.join(format!("{name}-{part}.png"));
            let pixels = unpack_image(&data).ok_or_else(|| tr!("This picture can't be read.").to_string())?;
            // De 0xAARRGGBB aux quatre octets RGBA, sans fond ni effets du rendu.
            let rgba: Vec<u8> = pixels.px.iter().flat_map(|c| c.rotate_left(8).to_be_bytes()).collect();
            image::save_buffer(&path, &rgba, pixels.w as u32, pixels.h as u32, image::ExtendedColorType::Rgba8)
                .map_err(|e| format!("{}\n{e}", path.display()))?;
        }
    }
    Ok(folder)
}
