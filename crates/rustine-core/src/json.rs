//! Projets `.nopi` et apparences `.nopiskin`.

use crate::field::Field;
use crate::model::{Module, Project};
use crate::skin::Skin;
use serde::Serialize;
use serde_json::{Value, json};

fn pretty(v: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    let format = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    v.serialize(&mut serde_json::Serializer::with_formatter(&mut out, format)).expect("écriture en mémoire");
    out.push(b'\n');
    out
}

pub fn project_to_json(p: &Project) -> Vec<u8> {
    let modules: Vec<Value> = p.modules.iter().map(Module::to_json).collect();
    pretty(&json!({"format": "nopi", "version": 1, "info": p.info.to_json(), "modules": modules}))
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
    let d: Value = serde_json::from_slice(json).map_err(|e| JsonError::Syntax(e.to_string()))?;
    if d["format"] != "nopi" {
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
            // projet d'avant l'éditeur d'apparence
            let old = Skin::preset(crate::field::integer(theme).unwrap_or(0) as usize);
            let s = &mut p.info.skin;
            (s.effect, s.accent, s.top, s.bottom, s.panel, s.label) = (old.effect, old.accent, old.top, old.bottom, old.panel, old.label);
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
    pretty(&json!({"format": "nopi-skin", "version": 1, "skin": s.to_json()}))
}
pub fn skin_from_json(json: &[u8]) -> Option<Skin> {
    let d: Value = serde_json::from_slice(json).ok()?;
    if d["format"] != "nopi-skin" || !d["skin"].is_object() {
        return None;
    }
    let mut s = Skin::default();
    read_skin(&d["skin"], &mut s);
    s.clean();
    Some(s)
}
