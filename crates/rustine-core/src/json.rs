//! Projets `.rustine` et apparences `.rustineskin`.

use crate::field::Field;
use crate::model::{Module, Project};
use crate::skin::{Effect, PRESET_IDS, Skin};
use serde::Serialize;
use serde_json::{Value, json};

/// Ancien nom du format : ces fichiers s'ouvrent encore, et sont réécrits sous le nouveau.
const OLD: &str = "nopi";

/// Projet ou version gardée, sous le nom actuel ou l'ancien.
pub fn is_project_file(p: &std::path::Path) -> bool {
    p.extension().is_some_and(|x| x == "rustine" || x == OLD)
}
pub fn is_skin_file(p: &std::path::Path) -> bool {
    p.extension().is_some_and(|x| x == "rustineskin" || x.to_str() == Some(&format!("{OLD}skin")))
}

/// Variables d'un ancien projet : `%nopi_last_file%` devient `%rustine_last_file%`, quelle que soit la casse.
fn rename_variables(v: &mut Value) {
    match v {
        Value::Object(o) => o.values_mut().for_each(rename_variables),
        Value::Array(a) => a.iter_mut().for_each(rename_variables),
        Value::String(s) => {
            let old = format!("%{OLD}_");
            while let Some(at) = s.to_ascii_lowercase().find(&old) {
                s.replace_range(at..at + old.len(), "%rustine_")
            }
        }
        _ => {}
    }
}

fn pretty(v: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    let format = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    v.serialize(&mut serde_json::Serializer::with_formatter(&mut out, format)).expect("écriture en mémoire");
    out.push(b'\n');
    out
}

pub fn project_to_json(p: &Project) -> Vec<u8> {
    let modules: Vec<Value> = p.modules.iter().map(Module::to_json).collect();
    pretty(&json!({"format": "rustine", "version": 1, "info": p.info.to_json(), "modules": modules}))
}

#[derive(Debug, PartialEq)]
pub enum JsonError {
    Syntax(String),
    NotAProject,
    Newer,
    UnknownModule(String),
}

fn read_skin(v: &Value, s: &mut Skin) {
    s.set_json(v);
    if v.get("modern").is_none() {
        s.infer_legacy_style()
    }
}

pub fn project_from_json(json: &[u8]) -> Result<Project, JsonError> {
    let json = json.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(json);
    let mut d: Value = serde_json::from_slice(json).map_err(|e| JsonError::Syntax(e.to_string()))?;
    if d["format"] == OLD {
        rename_variables(&mut d["modules"])
    } else if d["format"] != "rustine" {
        return Err(JsonError::NotAProject);
    }
    if crate::field::integer(&d["version"]) != Some(1) {
        return Err(JsonError::Newer);
    }
    let mut p = Project::default();
    let info = &d["info"];
    p.info.set_json(info);
    match (info.get("theme"), info.get("skin")) {
        (_, Some(skin)) => {
            p.info.skin = Skin::default();
            read_skin(skin, &mut p.info.skin)
        }
        (Some(theme), None) => {
            // Avant l'éditeur d'apparence, le projet ne stockait que le numéro de la palette.
            let id = crate::field::integer(theme).unwrap_or(0) as usize;
            let s = &mut p.info.skin;
            (s.effect, s.accent, s.top, s.bottom, s.panel, s.label) = match id {
                // Palettes retirées du studio.
                5 => (Effect::None, 0xE2E4E9, 0x1C1D20, 0x1C1D20, 0x2D2F34, 0xB9BBC2),
                6 => (Effect::None, 0x05678C, 0xFAFDFF, 0xDEEEF7, 0xFFFFFF, 0x436575),
                7 => (Effect::None, 0xBEA1FF, 0x141530, 0x211638, 0x27254B, 0xC5BDE6),
                8 => (Effect::None, 0x88FFAB, 0x031109, 0x031109, 0x06190D, 0x58C881),
                _ => {
                    let old = Skin::preset(PRESET_IDS.iter().position(|&n| n == id).unwrap_or(0));
                    (old.effect, old.accent, old.top, old.bottom, old.panel, old.label)
                }
            };
        }
        _ => {}
    }
    p.info.skin.clean();
    for v in d["modules"].as_array().into_iter().flatten() {
        p.modules.push(Module::from_json(v).ok_or_else(|| JsonError::UnknownModule(v["module"].as_str().unwrap_or("").into()))?)
    }
    crate::model::clamp_jumps(&mut p.modules);
    Ok(p)
}

/// Un module seul, pour le presse-papiers.
pub fn module_to_json(m: &Module) -> String {
    String::from_utf8(pretty(&m.to_json())).expect("JSON en UTF-8")
}
pub fn module_from_json(json: &[u8]) -> Option<Module> {
    Module::from_json(&serde_json::from_slice(json).ok()?)
}

pub fn skin_to_json(s: &Skin) -> Vec<u8> {
    pretty(&json!({"format": "rustine-skin", "version": 1, "skin": s.to_json()}))
}
pub fn skin_from_json(json: &[u8]) -> Option<Skin> {
    let d: Value = serde_json::from_slice(json).ok()?;
    let known = d["format"] == "rustine-skin" || d["format"].as_str() == Some(&format!("{OLD}-skin"));
    if !known || !d["skin"].is_object() {
        return None;
    }
    let mut s = Skin::default();
    read_skin(&d["skin"], &mut s);
    s.clean();
    Some(s)
}
