//! Données d'un patch : le projet, ajouté à la fin du modèle exécutable.

use crate::Bytes;
use crate::field::{Field, Reader};
use crate::model::{Module, Project};
use std::path::Path;

const MAGIC: &[u8; 8] = b"RUSTINE1";
const VERSION: u32 = 7;
const FOOTER: usize = 16;
pub const SIGNATURE_SIZE: usize = 64;

pub fn serialize_parts(info: &crate::model::PatchInfo, modules: &[Module]) -> Bytes {
    let mut out = Bytes::new();
    VERSION.write(&mut out);
    info.write(&mut out);
    (modules.len() as u64).write(&mut out);
    modules.iter().for_each(|m| m.write(&mut out));
    out
}
pub fn serialize(p: &Project) -> Bytes {
    serialize_parts(&p.info, &p.modules)
}

pub fn deserialize(data: &[u8]) -> Option<Project> {
    let mut r = Reader::new(data);
    r.version = r.num(4) as u32;
    if !(1..=VERSION).contains(&r.version) {
        return None;
    }
    let mut p = Project { info: Field::read(&mut r), modules: vec![] };
    if r.version == 1 {
        p.info.skin.infer_legacy_style();
    }
    p.modules = Field::read(&mut r);
    r.finished().then_some(p)
}

/// Sans ce qui ne sert qu'au studio.
pub fn stripped(mut p: Project) -> Project {
    p.info.music_path.clear();
    p.info.icon_path.clear();
    for m in &mut p.modules {
        match m {
            Module::SnrPatch(s) => s.entries.iter_mut().for_each(|e| e.comment.clear()),
            Module::OffsetPatch(o) if o.skip_old_bytes => o.entries.iter_mut().for_each(|e| e.old_byte = 0),
            _ => {}
        }
    }
    p
}

pub type Cipher<'a> = &'a dyn Fn(&mut Bytes);

pub fn build_executable(stub: &[u8], project: Project, cipher: Option<Cipher>) -> Bytes {
    let mut data = serialize(&stripped(project));
    if let Some(c) = cipher {
        c(&mut data)
    }
    let mut out = Vec::with_capacity(stub.len() + data.len() + FOOTER + SIGNATURE_SIZE);
    out.extend_from_slice(stub);
    out.extend_from_slice(&data);
    (data.len() as u64).write(&mut out);
    out.extend_from_slice(MAGIC);
    out
}

pub fn deserialize_embedded(image: &[u8], cipher: Option<Cipher>) -> Option<Project> {
    let (body, footer) = image.split_last_chunk::<FOOTER>()?;
    let size = u64::from_le_bytes(footer[..8].try_into().unwrap());
    if &footer[8..] != MAGIC || size > body.len() as u64 {
        return None;
    }
    let payload = &body[body.len() - size as usize..];
    match cipher {
        None => deserialize(payload),
        Some(c) => {
            let mut clear = payload.to_vec();
            c(&mut clear);
            deserialize(&clear)
        }
    }
}

pub fn read_file(p: &Path) -> Option<Bytes> {
    p.is_file().then(|| std::fs::read(p).ok()).flatten()
}
pub fn write_file(p: &Path, data: &[u8]) -> bool {
    std::fs::write(p, data).is_ok()
}
