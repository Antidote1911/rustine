//! Messages traduits : aucun oubli dans les sources, mêmes arguments, caractères de la fenêtre du patch.
#![allow(clippy::useless_vec)]

#[macro_use]
mod common;
use common::*;
use rustine_core::messages::*;
use rustine_core::model::MODULE_TITLES;
use rustine_core::msg;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn holes(t: &str) -> BTreeSet<u8> {
    t.as_bytes().windows(3).filter(|w| w[0] == b'{' && w[2] == b'}').map(|w| w[1]).collect()
}
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.path().is_dir() { sources(&e.path(), out) } else { out.push(e.path()) }
    }
}

#[test]
fn catalogue() {
    let mut known = BTreeSet::new();
    for m in MESSAGES {
        assert!(known.insert(m[0].to_string()), "doublon : {}", m[0]);
        for t in &m[1..] {
            let same = holes(t) == holes(m[0]) && t.ends_with(' ') == m[0].ends_with(' ');
            assert!(!t.is_empty() && same && t.chars().all(|c| c < '\u{100}'), "traduction : {}", m[0]);
        }
    }
    let mut files = vec![];
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let stub = crates.join("rustine-stub/src");
    sources(&crates.join("rustine-core/src"), &mut files);
    sources(&stub, &mut files);
    let call = fancy_regex::Regex::new(r#"\bmsg!\(\s*"((?:[^"\\]|\\.)*)""#).unwrap();
    let mut used: BTreeSet<String> = MODULE_TITLES.iter().map(|t| t.to_string()).collect();
    for f in files.iter().filter(|f| !f.ends_with("messages.rs")) {
        let s = std::fs::read_to_string(f).unwrap_or_default();
        for c in call.captures_iter(s.as_str()) {
            used.insert(c.unwrap().get(1).unwrap().as_str().replace("\\n", "\n").replace("\\\"", "\"").replace("\\\\", "\\"));
        }
    }
    let missing: Vec<_> = used.difference(&known).collect();
    assert!(missing.is_empty(), "sans traduction : {missing:#?}");
    if stub.exists() {
        let useless: Vec<_> = known.difference(&used).collect();
        assert!(useless.is_empty(), "traductions inutiles : {useless:#?}");
    }
    assert!(used.len() > 150);

    set_language(Language::French);
    assert_eq!(msg!("Can't write {1}: {2}", "{2}", "x"), "Impossible d'écrire {2} : x");
    assert_eq!(msg!("inconnu {1}", "a"), "inconnu a");
    let (d, h) = (Dir::new(), FakeHost::default());
    assert!(!run(&h, d.path(), &modules![deleting("nulle-part")]) && h.saw("[Supprimer un fichier]\nFichier introuvable : "));
    set_language(Language::English);
    assert_eq!(msg!("Can't read {1}", "a"), "Can't read a");
}
