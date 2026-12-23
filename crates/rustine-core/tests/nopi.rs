//! Comparaison avec le code C++ de Nopi : NOPI_REF=… cargo test --test nopi
//! `NOPI_REF projet.nopi données.bin copie.nopi` : lit un projet avec Nopi, puis écrit ses données et son JSON.

use rustine_core::{json, payload};
use serde_json::{Value, json};
use std::process::Command;

/// Donne à chaque champ une valeur inhabituelle.
fn wild(v: &mut Value, key: &str, n: &mut i64) {
    *n += 1;
    // Énumérations : un numéro inconnu n'est pas corrigé au même moment des deux côtés.
    let list = ["effect", "mode", "query", "to", "known", "ifExists", "when", "edition", "arch", "from", "style", "text", "match"];
    match v {
        Value::Number(x) if list.contains(&key) => *x = (1 + *n % 2).into(),
        Value::Object(o) => o.iter_mut().filter(|(k, _)| *k != "module").for_each(|(k, v)| wild(v, k, n)),
        Value::Array(a) => a.iter_mut().for_each(|v| wild(v, key, n)),
        Value::Bool(b) => *b = !*b,
        Value::Number(x) => *x = ((x.as_i64().unwrap() + *n) % if x.as_i64().unwrap() > 255 { 1 << 31 } else { 200 }).into(),
        Value::String(s) if s.starts_with("0x") => *s = format!("0x{:x}", 0x1234_5678_9abc_def0u64 + *n as u64),
        Value::String(s) if ["data", "background", "glyphs"].contains(&key) => *s = "AAEC/w==".into(),
        Value::String(s) if !["icon", "music", "logoImage", "imageA", "imageB", "pixels", "order"].contains(&key) => {
            *s = format!("é « {key} » \"{n}\"\n\t\\ 🙂")
        }
        _ => {}
    }
}

#[test]
fn same_payload() {
    let Ok(nopi) = std::env::var("NOPI_REF") else { return eprintln!("NOPI_REF absent : test ignoré") };
    let dir = tempfile::tempdir().unwrap();
    use rustine_core::model::*;
    let mut modules: Vec<Module> = (0..MODULE_KEYS.len()).map(|i| Module::new(i).unwrap()).collect();
    // Une entrée par défaut dans chaque liste.
    for m in &mut modules {
        match m {
            Module::RegistryPaths(m) => m.entries.push(Default::default()),
            Module::OffsetPatch(m) => m.entries.push(Default::default()),
            Module::SnrPatch(m) => m.entries.push(Default::default()),
            Module::TextPatch(m) => m.entries.push(Default::default()),
            Module::Loader(m) => m.entries.push(Default::default()),
            Module::SetFolder(m) => m.entries.push(Default::default()),
            Module::AttachedFolder(m) => {
                m.files.push(Default::default());
                m.empty_folders.push(String::new())
            }
            _ => {}
        }
    }
    let mut base: Value = serde_json::from_slice(&json::project_to_json(&Project { modules, ..Default::default() })).unwrap();
    let skin = &mut base["info"]["skin"];
    skin["stops"] = json!([{"position": 30, "color": 5, "opacity": 40}, {"position": 60, "color": 7, "opacity": 140}]);
    skin["layerNames"] = json!(["a", "b"]);
    skin["extraLayers"] = json!([{"area": {"x": 1, "y": 2, "w": 30, "h": 40, "hidden": false}, "pixels": ""}]);
    base["info"]["scrollText"] = "x".into();
    for round in 0..8 {
        let mut v = base.clone();
        if round > 0 {
            for part in ["info", "modules"] {
                wild(&mut v[part], part, &mut (round * 37))
            }
        }
        if round % 2 == 1 {
            // comme un projet enregistré par une version précédente
            let skin = v["info"]["skin"].as_object_mut().unwrap();
            ["modern", "progress", "primary"].iter().for_each(|k| drop(skin.remove(*k)));
        }
        let project = dir.path().join("p.nopi");
        std::fs::write(&project, serde_json::to_vec(&v).unwrap()).unwrap();
        let (bin, copy) = (dir.path().join("bin"), dir.path().join("copy.nopi"));
        let r = Command::new(&nopi).args([&project, &bin, &copy]).output().unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        let ours = json::project_from_json(&std::fs::read(&project).unwrap()).unwrap();
        let theirs = std::fs::read(&bin).unwrap();
        assert_eq!(payload::deserialize(&theirs).as_ref(), Some(&ours), "tour {round}");
        assert!(payload::serialize(&ours) == theirs, "tour {round}");
        assert_eq!(String::from_utf8(json::project_to_json(&ours)), String::from_utf8(std::fs::read(&copy).unwrap()), "tour {round}");
    }
}
