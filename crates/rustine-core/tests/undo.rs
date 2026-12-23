//! Simulation, inspection, mémoire des réponses, restauration tout ou rien.
#![allow(clippy::useless_vec)]

#[macro_use]
mod common;
use common::*;
use rustine_core::binary::md5;
use rustine_core::engine::{Engine, PatchState, RunOptions};
use rustine_core::model::*;
use rustine_core::regfile::RegValue;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

fn part(p: &str, b: u8, executable: bool) -> FolderFile {
    FolderFile { path: p.into(), data: vec![b], executable }
}
fn state(h: &FakeHost, d: &Dir, m: &[Module]) -> PatchState {
    Engine::new(h, &project(m), options(d.path())).inspect()
}
/// Vrai : le patch était déjà appliqué.
fn again(h: &FakeHost, d: &Dir, m: &[Module]) -> (bool, bool) {
    let p = project(m);
    let mut e = Engine::new(h, &p, RunOptions { skip_applied: true, ..options(d.path()) });
    let ok = e.run();
    (ok, e.already_applied())
}

/// Ajouté puis changé par un autre module : la restauration l'enlève quand même.
#[test]
fn added_then_changed() {
    let d = Dir::new();
    let add = |p: &str, v: u8| AttachedFile { to: Destination::Patcher, ..file(p, IfExists::Overwrite, &[v]) };
    let mut folder = AttachedFolder { path: "mods".into(), if_exists: IfExists::Overwrite, ..Default::default() };
    folder.files = vec![part("1", 7, false), part("s/2", 8, false)];
    let x = "new/x";
    let scripts = [
        modules![add(x, 7), byte(x, 7, 8)],
        modules![add(x, 7), byte(x, 7, 8), byte(x, 8, 9)],
        modules![folder, byte("mods/s/2", 8, 9)],
        modules![add(x, 7), deleting(x)],
        modules![add(x, 7), moving(x, "other/y", false)],
        modules![add(x, 7), byte(x, 7, 8), moving(x, "other/y", false)],
        modules![add("own", 7), byte("own", 7, 8)], // existait avant : l'original revient
        modules![moving("own", "old/", false), add("own", 7), byte("own", 7, 8)],
        modules![moving("own", "old/", false), add("own", 7)],
        modules![moving("own", "old/", false), add("own", 7), deleting("own")],
        modules![finding("", "x", "found_file", true), add(x, 7), byte(x, 7, 8)],
    ];
    for (i, m) in scripts.iter().enumerate() {
        for runs in 1..=2 {
            if runs == 2 && m.iter().any(|m| matches!(m, Module::MoveFile(_))) {
                continue; // un second déplacement écraserait le premier
            }
            d.wipe();
            d.put("own", &[1]);
            let before = d.contents();
            let h = FakeHost::default();
            h.overwrite.set(true);
            for _ in 0..runs {
                assert!(run(&h, d.path(), m) || i == 10, "{i}") // [Find Next File] ne trouve rien
            }
            h.clear();
            let mut restored = restore(&h, d.path(), m);
            if i == 6 && runs == 2 {
                restored &= restore(&h, d.path(), m) // une restauration par passage
            }
            assert!(restored, "script {i}, {runs} fois :\n{}", h.logs.borrow());
            assert_eq!(d.contents(), before, "script {i}, {runs} fois :\n{}", h.logs.borrow());
        }
    }
    // Rien de ce que l'utilisateur a pu écrire n'est perdu : sa version, sauvegardée par un second passage, revient.
    d.wipe();
    let h = FakeHost::default();
    h.overwrite.set(true);
    assert!(run(&h, d.path(), &scripts[0]));
    d.put(x, &[50]);
    assert!(run(&h, d.path(), &scripts[0]) && restore(&h, d.path(), &scripts[0]) && d.get(x) == [50]);
    // Déplacé, puis modifié par l'utilisateur : remis à sa place, pas enlevé.
    d.wipe();
    assert!(run(&h, d.path(), &scripts[4]));
    d.put("other/y", &[50]);
    assert!(!restore(&h, d.path(), &scripts[4]) && d.get(x) == [50]);
}

fn reset(d: &Dir) {
    d.wipe();
    let files: [(&str, &[u8]); 8] = [
        ("app/game", &[1, 2, 3]),
        ("app/old/a", &[1]),
        ("app/same", &[7]),
        ("app/diff", &[8]),
        ("app/gone", &[9]),
        ("loop/1.x", &[1]),
        ("loop/2.x", &[5]),
        ("loop/sub/3.x", &[1]),
    ];
    d.mkdir("app/data");
    files.iter().for_each(|(n, b)| d.put(n, b));
}

/// La simulation n'écrit rien et annonce exactement ce que fait ensuite le patch ; l'inspection le reconnaît.
#[test]
fn simulation() {
    let d = Dir::new();
    let f = |p, rule| file(p, rule, &[7]);
    let text = text_patch("app/new/t", &[("ab", "xyz")]);
    let tool = AttachedFile { execute: true, delete_after: true, ..f("app/tool", IfExists::Ask) };
    let mut folder = AttachedFolder { path: "app".into(), if_exists: IfExists::Different, ..Default::default() };
    folder.files = vec![part("same", 7, false), part("diff", 7, true), part("d/e/f", 7, false)];
    folder.empty_folders = vec!["void".into()];
    let check = FileCheck { target: "app/moved/game".into(), check_md5: true, writable: true, md5: md5(&[4, 2, 3]), ..Default::default() };
    let set = SetFolder { variable: "dst".into(), ask: false, contains: "game".into(), entries: vec![in_folder("app/moved")] };
    let scripts = [
        modules![byte("app/game", 1, 4), byte("app/game", 4, 5), beside("n/x", Destination::Target, "app/game")],
        // la suite dépend de fichiers simulés
        modules![byte("app/game", 1, 4), moving("app/game", "app/moved/", false), check, set, beside("late", Destination::Variable, "dst")],
        modules![file("app/new/t", IfExists::Ask, b"ab ab"), text, deleting("app/gone")],
        modules![folder, tool, f("app/same", IfExists::Rename), f("app/same", IfExists::Rename), file("app/diff", IfExists::Skip, &[1])],
        modules![
            file("loop/0.x", IfExists::Ask, &[1]),
            deleting("loop/2.x"),
            finding("loop", "*.x", "f", true),
            event(EventWhen::Fails, false, 3, false),
            snr("%f%", &[("01", "02", 0)]),
            event(EventWhen::Any, false, 3, true)
        ],
        modules![deleting("app/gone"), file("app/gone", IfExists::Ask, &[9])], // revenu à l'identique
        modules![moving("app/old/a", "app/a", false), moving("app/a", "app/old/a", false)],
        modules![byte("app/none", 1, 2), byte("app/game", 1, 4)], // échec partiel
    ];
    for (n, m) in scripts.iter().enumerate() {
        reset(&d);
        let before = d.tree();
        let (h, real) = (FakeHost::default(), FakeHost::default());
        let done = run(&real, d.path(), m);
        let after = d.tree();
        let expected = if n >= 5 { PatchState::Unknown } else { PatchState::Applied }; // 5 et 6 ne changent rien, 7 pose une question
        let logged = real.logs.borrow().clone();
        assert_eq!(state(&real, &d, m), expected, "{n}");
        assert!(d.tree() == after && *real.logs.borrow() == logged, "{n}");
        if expected == PatchState::Applied && n != 3 {
            assert_eq!(again(&real, &d, m), (true, true), "{n}"); // le script 3 lance un programme
            assert!(d.tree() == after);
        }
        restore(&real, d.path(), m);
        assert_eq!(state(&real, &d, m), PatchState::Unknown, "{n}"); // restauré
        reset(&d);
        assert_eq!(state(&real, &d, m), PatchState::Unknown, "{n}"); // jamais patché
        let start = d.tree();
        let predicted = Engine::new(&h, &project(m), RunOptions { simulate: true, ..options(d.path()) }).run();

        let (mut did, mut backups) = (BTreeSet::new(), 0);
        for (p, x) in &after {
            if p.contains(".rustine-added") {
                continue;
            }
            if p.ends_with(".bak") {
                backups += 1
            } else if let Some(folder) = p.strip_suffix('/').filter(|_| !before.contains_key(p)) {
                did.insert(format!("New folder: {folder}"));
            } else if !before.contains_key(p) {
                did.insert(format!("Added: {p}"));
            } else if before[p].0 != x.0 {
                did.insert(format!("Modified: {p}"));
            }
        }
        did.extend(before.keys().filter(|p| !after.contains_key(*p)).map(|p| format!("Deleted: {p}")));
        let logs = h.logs.borrow();
        let changes = logs.split("[Changes]").nth(1).unwrap();
        let kinds = ["Added: ", "Modified: ", "Deleted: ", "New folder: "];
        let said: BTreeSet<String> = changes
            .lines()
            .filter(|l| kinds.iter().any(|k| l.starts_with(k)))
            .map(|l| l.rsplit_once(" (").map_or(l, |x| x.0).to_string())
            .collect();
        assert_eq!((said, predicted), (did.clone(), done), "script {n}\n{logs}");
        assert!(d.tree() == start && h.executed.get() + h.attributed.get() == 0);
        assert!(did.is_empty() || logs.contains(&format!("{backups} new backup")), "script {n}\n{logs}");
    }

    // Accès refusé, registre, programme, restauration.
    reset(&d);
    let start = d.tree();
    let h = FakeHost::default();
    let sim = |m: &[Module], assume_writable| {
        Engine::new(&h, &project(m), RunOptions { simulate: true, assume_writable, ..options(d.path()) }).run()
    };
    *h.locked.borrow_mut() = "app".into();
    let deep = modules![f("app/z/y", IfExists::Ask)];
    assert!(!sim(&deep, false) && h.saw("No write access in"));
    assert!(sim(&deep, true));
    let rp = RegistryPatch { text: "REGEDIT4\n[HKLM\\K]\n\"n\"=dword:00000005\n".into(), ..Default::default() };
    let time = |write| FileTime { target: "app/game".into(), variable: "t".into(), write, ..Default::default() };
    let loader = Loader { target: "app/game".into(), ..Default::default() };
    assert!(sim(&modules![rp, loader, time(false), time(true)], true) && h.applied.borrow().is_empty());
    assert!(h.saw("n = 5") && h.saw("Start: ") && h.saw("Dates changed: "));
    assert!(sim(&modules![f("app/diff", IfExists::Ask)], true) && h.overwrite_questions.get() == 0 && h.saw("will ask before overwriting"));
    let p = project(&modules![byte("app/game", 1, 2)]);
    assert!(!Engine::new(&h, &p, RunOptions { simulate: true, ..options(d.path()) }).restore() && d.tree() == start);
}

#[test]
fn inspection() {
    let (d, h) = (Dir::new(), FakeHost::default());
    reset(&d);
    d.put("app/t", b"one two");
    let t = text_patch("app/t", &[("one", "one more"), ("two", "2")]); // « one » reste trouvable : à ne pas refaire
    let m = modules![t, file("app/n", IfExists::Ask, &[7]), byte("app/game", 1, 4)];
    assert_eq!(state(&h, &d, &m), PatchState::Unknown);
    assert!(run(&h, d.path(), &m));
    assert_eq!(state(&h, &d, &m), PatchState::Applied);
    assert_eq!(again(&h, &d, &m), (true, true));
    assert_eq!(d.get("app/t"), b"one more 2");
    d.put("app/n", &[99]); // changé par l'utilisateur
    assert_eq!(state(&h, &d, &m), PatchState::Changed);
    assert!(!again(&h, &d, &m).1);
    reset(&d);
    d.put("app/t", b"one two");
    assert!(run(&h, d.path(), &m));
    std::fs::remove_file(d.at("app/n")).unwrap();
    assert_eq!(state(&h, &d, &m), PatchState::Partial); // un fichier ajouté manque
    d.put("app/t", b"a newer game");
    d.put("app/game", &[50]);
    assert_eq!(state(&h, &d, &m), PatchState::Unknown); // programme mis à jour
    // Sans sauvegarde : seuls les octets renseignent.
    reset(&d);
    let bytes = modules![byte("app/game", 1, 4)];
    assert!(run(&h, d.path(), &bytes));
    std::fs::remove_file(d.at("app/game.bak")).unwrap();
    assert_eq!(state(&h, &d, &bytes), PatchState::Applied);
    // Contrôle sur l'original, puis question sans réponse.
    reset(&d);
    let original = FileCheck { target: "app/game".into(), check_md5: true, md5: md5(&[1, 2, 3]), ..Default::default() };
    let checked = modules![original, event(EventWhen::Fails, true, 1, false), byte("app/game", 1, 4)];
    assert!(run(&h, d.path(), &checked));
    assert_eq!(state(&h, &d, &checked), PatchState::Applied);
    assert_eq!(state(&h, &d, &modules![byte("nowhere", 1, 4), byte("app/game", 1, 4)]), PatchState::Unknown);
    // Un déplacement seul ne prouve rien.
    reset(&d);
    let mv = modules![moving("app/old/a", "app/b", false)];
    assert!(run(&h, d.path(), &mv));
    assert_eq!(state(&h, &d, &mv), PatchState::Unknown);
    // Registre
    let r = modules![RegistryPatch { text: "REGEDIT4\n[HKLM\\K]\n\"n\"=dword:00000005\n".into(), ..Default::default() }];
    assert_eq!(state(&h, &d, &r), PatchState::Unknown);
    h.reg.borrow_mut().insert(r"HKLM\K|n".into(), RegValue { kind: 4, data: vec![5, 0, 0, 0] });
    assert_eq!(state(&h, &d, &r), PatchState::Applied);
    assert!(h.applied.borrow().is_empty() && h.folder_questions.get() + h.executed.get() == 0);
}

/// L'état se retrouve, et la restauration ne repose pas la question.
#[test]
fn remembered_answers() {
    let (d, h) = (Dir::new(), FakeHost::default());
    let both = || {
        d.wipe();
        d.put("a/game", b"one two");
        d.put("b/game", b"one two");
        d.mkdir("patch");
        d.mkdir("out");
    };
    let find = SetFolder { variable: "game".into(), contains: "game".into(), entries: vec![in_folder(".")], ask: true };
    let t = text_patch("%game%/game", &[("one", "one more")]);
    let out = AttachedFile { select_path: true, ..file("x.txt", IfExists::Ask, &[7]) };
    let p = project(&modules![find, t, beside("mods/x", Destination::Variable, "game"), beside("y", Destination::Ask, ""), out]);
    let o = RunOptions { skip_applied: true, ..options(&d.at("patch")) };
    let engine = || Engine::new(&h, &p, o.clone());
    let export = |p: &Path| *h.export.borrow_mut() = p.to_str().unwrap().into();
    let apply = |game: &str| {
        h.answers(d.at(game));
        export(&d.at("out").join(game));
        let mut e = engine();
        assert!(e.run(), "{}", h.logs.borrow());
        h.silent();
        h.export.borrow_mut().clear();
        h.folder_questions.set(0);
        e.already_applied()
    };
    let known = || h.memory.borrow().len();
    both();
    let start = d.contents();
    assert_eq!(engine().inspect(), PatchState::Unknown);
    assert!(!apply("a") && known() == 1);
    assert!(engine().inspect() == PatchState::Applied && h.folder_questions.get() == 0);
    let once = d.tree();
    assert!(apply("a") && d.tree() == once); // même dossier choisi : rien n'est refait
    assert!(engine().restore() && h.folder_questions.get() == 0 && known() == 0 && d.contents() == start);
    assert!(h.saw("Chosen when patching: "));
    // Deux copies patchées : seul l'utilisateur sait laquelle.
    assert!(!apply("a") && !apply("b") && engine().inspect() == PatchState::Unknown);
    assert!(!engine().restore() && h.folder_questions.get() > 0 && known() == 1);
    h.answers(d.at("b"));
    h.folder_questions.set(0);
    assert!(engine().restore() && h.folder_questions.get() == 1);
    assert_eq!((d.get("b/game"), d.get("a/game")), (b"one two".to_vec(), b"one more two".to_vec()));
    assert!(!d.there("out/b") && d.there("out/a"));
    h.silent();
    assert!(engine().inspect() == PatchState::Applied && engine().restore() && known() == 0 && d.contents() == start); // il n'en reste qu'une
    // Dossier disparu : on redemande. Simulation, refus : rien n'est noté.
    assert!(!apply("a"));
    std::fs::rename(d.at("a"), d.at("c")).unwrap();
    h.answers(d.at("c"));
    assert!(!engine().restore() && h.folder_questions.get() > 0); // l'export, noté avec l'ancien dossier, reste à enlever
    assert_eq!(d.get("c/game"), b"one two");
    h.memory.borrow_mut().clear();
    both();
    h.answers(d.at("a"));
    export(&d.at("out/a"));
    assert!(Engine::new(&h, &p, RunOptions { simulate: true, ..o.clone() }).run() && known() == 0);
    // Un fichier exporté puis changé par l'utilisateur est gardé.
    assert!(!apply("a"));
    d.put("out/a", &[99]);
    assert!(!engine().restore() && d.get("out/a") == [99] && h.saw("Changed since the patch"));
    // Cible choisie à la main.
    both();
    h.memory.borrow_mut().clear();
    let q = project(&modules![text_patch("game", &[("one", "one more")])]);
    let direct = || Engine::new(&h, &q, o.clone());
    h.answers(d.at("a/game"));
    assert!(direct().run());
    h.silent();
    assert!(direct().inspect() == PatchState::Applied && direct().restore() && d.get("a/game") == b"one two" && known() == 0);
}

/// Un échec ou une annulation remet tout comme avant, puis on peut recommencer.
#[test]
fn all_or_nothing() {
    let d = Dir::new();
    let over = AttachedFile { overwrite: true, ..file("over", IfExists::Ask, &[8]) };
    let folder = AttachedFolder { path: "mods".into(), files: vec![part("1", 1, false), part("2/3", 2, false)], ..Default::default() };
    let m = modules![
        byte("a", 1, 11),
        moving("a", "moved/", false),
        moving("b", "c", true),
        byte("c", 2, 22),
        file("new/deep/x", IfExists::Ask, &[7]),
        deleting("d"),
        folder,
        over,
        byte("last", 5, 6),
        byte("mods/1", 1, 12),
        moving("mods/2/3", "moved/3", false)
    ];
    let patched = || {
        d.wipe();
        for (n, v) in [("a", 1), ("b", 2), ("c", 3), ("d", 4), ("last", 5), ("over", 9)] {
            d.put(n, &[v])
        }
        let original = d.contents();
        assert!(run(&FakeHost::default(), d.path(), &m));
        let last = d.at("last"); // rendu inscriptible pendant la restauration
        let mut p = last.metadata().unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(last, p).unwrap();
        original
    };
    let retry = |original: &BTreeMap<String, Vec<u8>>| restore(&FakeHost::default(), d.path(), &m) && d.contents() == *original;
    let p = project(&m);
    let mut broken = 0;
    for n in 0.. {
        // chaque remplacement échoue à son tour
        let (original, before) = (patched(), d.tree());
        let h = FakeHost::default();
        h.replaces_left.set(n);
        let mut e = Engine::new(&h, &p, options(d.path()));
        if e.restore() {
            assert!(d.contents() == original && !e.restore_undone());
            break;
        }
        broken += 1;
        assert!(e.restore_undone() && h.saw("put back as it was before"), "{}", h.logs.borrow());
        assert_eq!(d.tree(), before);
        assert!(retry(&original));
    }
    assert!(broken >= 3);
    broken = 0;
    for n in 1..40 {
        // annulation après chaque ligne du journal
        let (original, before) = (patched(), d.tree());
        let h = FakeHost::default();
        let cancel = Arc::new(AtomicBool::new(false));
        *h.cancel.borrow_mut() = Some((n, cancel.clone()));
        let mut e = Engine::new(&h, &p, RunOptions { cancel: Some(cancel), ..options(d.path()) });
        if e.restore() {
            continue; // plus rien à annuler
        }
        broken += 1;
        assert!(e.restore_undone(), "{n}\n{}", h.logs.borrow());
        assert_eq!(d.tree(), before, "{n}");
        assert!(retry(&original), "{n}");
    }
    assert!(broken >= 5);
    #[cfg(unix)]
    {
        // dossier devenu protégé : dernier fichier impossible à enlever
        use std::os::unix::fs::PermissionsExt;
        let mode = |m| std::fs::set_permissions(d.at("mods/2"), std::fs::Permissions::from_mode(m)).unwrap();
        let original = patched();
        let before = d.tree();
        mode(0o500);
        let h = FakeHost::default();
        let mut e = Engine::new(&h, &p, options(d.path()));
        let ok = e.restore();
        if ok {
            return; // root passe outre
        }
        mode(0o755);
        assert!(e.restore_undone() && d.tree() == before && retry(&original));
    }
    // Ce qui ne se restaure pas n'annule pas le reste.
    patched();
    d.put("new/deep/x", &[99]);
    std::fs::remove_file(d.at("last.bak")).unwrap();
    let h = FakeHost::default();
    let mut e = Engine::new(&h, &p, options(d.path()));
    assert!(!e.restore() && !e.restore_undone() && d.get("a") == [1] && d.get("new/deep/x") == [99] && !d.there("mods"));
    assert!(d.contents().keys().all(|p| !p.contains(".rustine-undo") && !p.contains(".rustine-tmp")));
}
