//! Application, conditions, registre, destinations, note des ajouts, [Loader].
#![allow(clippy::useless_vec)]

#[macro_use]
mod common;
use common::*;
use rustine_core::binary::{crc32, md5};
use rustine_core::engine::{Engine, RunOptions};
use rustine_core::host::*;
use rustine_core::model::*;
use rustine_core::regfile::RegValue;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn offsets() {
    let (d, h) = (Dir::new(), FakeHost::default());
    let go = |m: &OffsetPatch| run(&h, d.path(), &modules![m]);
    d.put("o", &[1, 2, 3]);
    let entry = |offset, old_byte, new_byte| OffsetEntry { offset, old_byte, new_byte };
    let mut o = OffsetPatch { target: "o".into(), old_size: 3, new_size: 4, check_crc: true, crc: crc32(&[1, 2, 3]), ..Default::default() };
    o.entries = vec![entry(1, 2, 9), entry(3, 0, 7)];
    assert!(go(&o));
    assert_eq!((d.get("o"), d.get("o.bak")), (vec![1, 9, 3, 7], vec![1, 2, 3]));
    assert!(go(&o) && h.saw("Already patched"));
    d.put("o", &[1, 5, 3]);
    assert!(!go(&o));
    assert_eq!(d.get("o"), [1, 5, 3]);
    o.check_crc = false;
    assert!(!go(&o) && h.saw("Wrong byte at 00000001"));
    o.skip_old_bytes = true;
    assert!(go(&o) && d.there("o.bak2")); // la première sauvegarde est gardée
    o.entries = vec![entry(99, 0, 1)];
    assert!(!go(&o));
    // Ajout de zéros seulement : la taille doit quand même changer.
    d.put("grow", &[1]);
    assert!(go(&OffsetPatch { target: "grow".into(), new_size: 3, ..Default::default() }));
    assert_eq!(d.get("grow"), [1, 0, 0]);
}

#[test]
fn scripts() {
    let (d, h) = (Dir::new(), FakeHost::default());
    let go = |m: &[Module]| run(&h, d.path(), m);
    d.put("s", &[0xE8, 1, 2, 0x74, 5]);
    let p = snr("s", &[("E8 ?? ?? 74 ??", "?? ?? ?? EB ??", 1)]);
    assert!(go(&modules![p]) && d.there("s.bak"));
    assert_eq!(d.get("s"), [0xE8, 1, 2, 0xEB, 5]);
    assert!(go(&modules![p]) && h.saw("already patched"));
    let p = snr("s", &[("11 22", "33 44", 1)]);
    assert!(!go(&modules![p]));
    // Échec -> saut au dernier module.
    let (a, b) = (file("sub/a", IfExists::Ask, &[1]), file("%VAR%_%rustine_cmd_var%_100%", IfExists::Ask, &[2]));
    let ev = event(EventWhen::Fails, false, 2, false);
    assert!(go(&modules![p, ev, a, b]) && !d.there("sub/a"));
    assert_eq!(d.get("value_cmd_100%"), [2]);
    assert!(go(&modules![a, ev, b])); // déjà à jour : pas de question
    d.put("value_cmd_100%", &[3]);
    assert!(!go(&modules![a, ev, b])); // refus d'écraser
    assert_eq!(d.get("value_cmd_100%"), [3]);
    assert!(d.there("sub/a"));
    assert!(!go(&modules![p, event(EventWhen::Fails, true, 1, false), a]));
    assert!(!go(&modules![event(EventWhen::Any, false, 1, true)]) && h.saw("Endless"));
}

#[test]
fn registry() {
    let (d, h) = (Dir::new(), FakeHost::default());
    let go = |m: &[Module]| run(&h, d.path(), m);
    h.reg.borrow_mut().insert(r"HKLM\K|P".into(), sz("\"C:\\Dir\\app.exe\""));
    h.reg.borrow_mut().insert(r"HKLM\K|D".into(), RegValue { kind: 4, data: vec![16, 0, 0, 0] });
    let entry = RegistryPathEntry { variable: "My_Path".into(), key: r"HKLM\K".into(), value: "P".into(), trim: true };
    let p = project(&modules![RegistryPaths { entries: vec![entry], ..Default::default() }]);
    let mut e = Engine::new(&h, &p, options(d.path()));
    assert!(e.run());
    assert_eq!((e.expand("%my_path%\\x").as_str(), e.expand("100% %").as_str()), ("C:\\Dir\\x", "100% %"));
    let mut c = RegistryCheck { key: r"HKLM\K".into(), value: "D".into(), expected: "0x10".into(), ..Default::default() };
    assert!(go(&modules![c]));
    c.expected = "17".into();
    assert!(!go(&modules![c]));
    (c.value, c.expected, c.multi_wildcard) = ("P".into(), "*APP.exe*".into(), true);
    assert!(go(&modules![c]));
    let rp = RegistryPatch { text: "REGEDIT4\n[HKLM\\K]\n\"n\"=\"$Name?$\"\n".into(), ..Default::default() };
    assert!(!go(&modules![rp]) && h.applied.borrow().is_empty()); // question annulée : rien d'écrit
    h.answers("a\\b\"c");
    assert!(go(&modules![rp]));
    assert_eq!(h.applied.borrow().last().unwrap().value.text(), "a\\b\"c");
}

#[test]
fn checks_and_dates() {
    let (d, h) = (Dir::new(), FakeHost::default());
    let go = |m: &[Module]| run(&h, d.path(), m);
    d.put("c", b"hello");
    let mut c = FileCheck { target: "c".into(), check_md5: true, md5: "5d41402abc4b2a76b9719d911017c592".into(), ..Default::default() };
    (c.check_pattern, c.at_offset, c.pattern, c.offset, c.writable) = (true, true, "6C 6C".into(), 2, true);
    assert!(go(&modules![c]));
    c.offset = 4;
    assert!(!go(&modules![c]));

    d.put("t1", &[1]);
    d.put("t2", &[1]);
    h.times.borrow_mut().insert("t1".into(), FileTimes { created: 1, accessed: 2, modified: 3 });
    h.times.borrow_mut().insert("t2".into(), FileTimes { created: 7, accessed: 8, modified: 9 });
    let time = |t: &str, v: &str, write| FileTime { target: t.into(), variable: v.into(), write, ..Default::default() };
    assert!(go(&modules![time("t1", "V", false), FileTime { created: false, ..time("t2", "v", true) }]));
    assert_eq!(h.times.borrow()["t2"], FileTimes { created: 7, accessed: 2, modified: 3 });
    assert!(!go(&modules![time("t2", "other", true)]));

    let mut w = WindowsCheck::default();
    assert!(!go(&modules![w]));
    // Un message ne change pas le résultat vu par [Event].
    let x = LogMessage { text: "x".into(), ..Default::default() };
    assert!(go(&modules![w, x, event(EventWhen::Fails, false, 2, false), deleting("none")]));
    h.version.set(Some(SystemVersion { major: 10, minor: 0, build: 19045, server: false, arm64: false }));
    assert!(go(&modules![w]));
    w.version = VersionMatch::Exactly;
    assert!(go(&modules![w]));
    w.build = 9600;
    assert!(!go(&modules![w]));
    w.version = VersionMatch::AtMost;
    assert!(!go(&modules![w]));
    (w.version, w.edition) = (VersionMatch::AtLeast, WindowsEdition::Server);
    assert!(!go(&modules![w]));
    (w.edition, w.arch) = (WindowsEdition::Desktop, WindowsArch::X64);
    assert!(go(&modules![w]));
}

#[test]
fn deletes_and_moves() {
    let (d, h) = (Dir::new(), FakeHost::default());
    let go = |m: &[Module]| run(&h, d.path(), m);
    let back = |m: &[Module]| restore(&h, d.path(), m);
    for (n, b) in [("a", 1), ("b", 2), ("c1", 3), ("old", 9)] {
        d.put(n, &[b])
    }
    // a : modifié puis déplacé ; b : déplacé sur un fichier existant puis modifié ; c1 : supprimé.
    let m = modules![byte("a", 1, 11), moving("a", "moved/", false), moving("b", "old", true), byte("old", 2, 22), deleting("c1")];
    assert!(go(&m) && !d.there("a") && !d.there("b") && !d.there("c1"));
    assert_eq!((d.get("moved/a"), d.get("old")), (vec![11], vec![22]));
    assert!(back(&m));
    assert_eq!((d.get("a"), d.get("b"), d.get("c1"), d.get("old")), (vec![1], vec![2], vec![3], vec![9]));
    assert_eq!(d.contents().len(), 4);
    assert!(!go(&modules![moving("b", "old", false)]) && !go(&modules![moving("b", "b", true)]) && !go(&modules![deleting("none")]));
    assert!(!back(&modules![moving("none", "none2", false)]));
    // Un déplacement qui n'a pas eu lieu ne touche à rien.
    assert!(back(&modules![moving("b", "old", false)]));
    assert_eq!((d.get("b"), d.get("old")), (vec![2], vec![9]));
}

#[test]
fn destinations() {
    let (d, h) = (Dir::new(), FakeHost::default());
    let go = |m: &[Module]| run(&h, d.path(), m);
    let back = |m: &[Module]| restore(&h, d.path(), m);
    let known = |path: &str, known| AttachedFile { known, ..beside(path, Destination::Known, "") };
    for n in ["one", "two", "home", "picked"] {
        d.mkdir(&format!("dest/{n}"))
    }
    d.put("dest/one/app", &[1]);
    d.put("dest/two/lib", &[1]);
    let patch = |t| byte(t, 1, 2);
    // Une variable inconnue ne devient pas un dossier.
    assert!(!go(&modules![beside("%rustine_last_path%/x", Destination::Path, "")]) && !d.there("%rustine_last_path%"));
    assert!(h.saw("Unknown variable: %rustine_last_path%"));
    assert!(!go(&modules![moving("dest/two/lib", "%none%/lib", false)]) && d.there("dest/two/lib"));
    // À côté d'une cible, quel que soit l'ordre des modules ; le dernier fichier est un autre.
    let mut m = modules![
        patch("dest/one/app"),
        patch("dest/two/lib"),
        beside("a/b/x", Destination::Target, "dest/one/app"),
        beside("/../y", Destination::Target, "dest/two/lib")
    ];
    assert!(go(&m) && d.there("dest/one/a/b/x") && d.there("dest/y"));
    assert!(back(&m) && !d.there("dest/one/a/b/x") && !d.there("dest/y"));
    assert_eq!(d.get("dest/one/app"), [1]);
    m.swap(0, 2);
    assert!(go(&m) && d.there("dest/one/a/b/x") && back(&m) && !d.there("dest/one/a/b/x"));
    // Cible supprimée ensuite par le patch.
    let m = modules![beside("x", Destination::Target, "dest/one/app"), deleting("dest/one/app")];
    assert!(go(&m) && d.there("dest/one/x") && back(&m) && !d.there("dest/one/x") && d.there("dest/one/app"));
    // Cible à joker : la même que celle choisie pour le patch.
    h.answers(d.at("dest/two/lib"));
    let m = modules![patch("*"), beside("x", Destination::Target, "*")];
    assert!(go(&m) && d.there("dest/two/x") && back(&m) && !d.there("dest/two/x"));
    h.silent();
    assert!(!go(&modules![beside("x", Destination::Target, "absent")]));
    // Dossier du patch, dossier connu.
    h.folders.borrow_mut().push((KnownFolder::Home, d.at("dest/home")));
    let m = modules![beside("dest/p\\q", Destination::Patcher, ""), known("/k/z", KnownFolder::Home)];
    assert!(go(&m) && d.there("dest/home/k/z") && d.there("dest/p/q"));
    assert!(back(&m) && !d.there("dest/home/k") && !d.there("dest/p"));
    assert!(!go(&modules![known("z", KnownFolder::Desktop)]));
    // Dossier choisi : une seule question.
    let m = modules![beside("1", Destination::Ask, ""), beside("s/2", Destination::Ask, "")];
    assert!(!go(&m));
    h.answers(d.at("dest/picked"));
    h.folder_questions.set(0);
    assert!(go(&m) && h.folder_questions.get() == 1 && d.there("dest/picked/1") && d.there("dest/picked/s/2"));
    assert!(back(&m) && h.folder_questions.get() == 1 && !d.there("dest/picked/1") && !d.there("dest/picked/s"));
    h.silent();
    // [File Check] désigne le dossier ; la restauration le retrouve, même si le fichier a été modifié ensuite.
    let c = FileCheck { target: "dest/one/app".into(), check_md5: true, md5: md5(&[1]), ..Default::default() };
    let m = modules![c, beside("%rustine_last_path%/x", Destination::Path, ""), patch("dest/one/app")];
    assert!(go(&m) && d.there("dest/one/x") && back(&m) && !d.there("dest/one/x"));

    // [Set Folder]
    let mut f = SetFolder { variable: "Game".into(), contains: "lib".into(), ask: false, entries: vec![] };
    f.entries = ["%none%", "dest/one", "dest/two/"].map(in_folder).into();
    let m = modules![f, beside("m/x", Destination::Variable, "game"), beside("%GAME%/y", Destination::Path, "")];
    assert!(go(&m) && d.there("dest/two/m/x") && d.there("dest/two/y") && back(&m) && !d.there("dest/two/m") && !d.there("dest/two/y"));
    // Le fichier qui prouve que c'est le bon dossier est supprimé par le patch.
    let m = modules![f, beside("x", Destination::Variable, "game"), deleting("%game%/lib")];
    assert!(go(&m) && d.there("dest/two/x") && !d.there("dest/two/lib"));
    assert!(back(&m) && !d.there("dest/two/x") && d.there("dest/two/lib"));
    let found = |e: FolderEntry| {
        h.clear();
        let f = SetFolder { entries: vec![e], ..f.clone() };
        go(&modules![f]) && h.saw(&format!("Game = {}\n", d.at("dest/two").display()))
    };
    assert!(found(in_folder("dest/two/lib"))); // un fichier : son dossier
    assert!(found(FolderEntry { from: FolderFrom::Known, known: KnownFolder::Home, subfolder: "../two".into(), ..Default::default() }));
    h.reg.borrow_mut().insert(r"HKLM\K|Icon".into(), sz(&format!("\"{}\",0", d.at("dest/two/lib").display())));
    let from_registry = |v: &str| FolderEntry { from: FolderFrom::Registry, value: v.into(), ..in_folder(r"HKLM\K") };
    assert!(found(from_registry("Icon")) && !found(from_registry("Other")));
    // Rien trouvé : la question, posée au plus trois fois ; l'échec est géré par [Event].
    (f.ask, f.entries) = (true, vec![]);
    h.answers(d.at("dest/one"));
    h.folder_questions.set(0);
    assert!(!go(&modules![f]) && h.folder_questions.get() == 3 && h.saw("lib is not in"));
    h.answers(d.at("dest/two"));
    assert!(go(&modules![f]));
    h.silent();
    let never = beside("never", Destination::Variable, "game");
    assert!(go(&modules![f, event(EventWhen::Fails, false, 2, false), never]));
    assert!(!go(&modules![f, never]) && h.saw("No folder was found for %game%"));
}

#[test]
fn created_folders() {
    let (d, h) = (Dir::new(), FakeHost::default());
    let go = |m: &[Module]| run(&h, d.path(), m);
    let back = |m: &[Module]| restore(&h, d.path(), m);
    let f = |p| file(p, IfExists::Ask, &[7]);
    d.mkdir("mk/old/empty");
    let m = modules![f("mk/new/a/b/1"), f("mk/new/c/2"), f("mk/old/empty/3"), f("mk/old/sub/4")];
    assert!(go(&m) && d.there("mk/new/a/b/1") && d.there("mk/new/.rustine-added") && !d.there("mk/new/a/.rustine-added"));
    assert!(d.there("mk/old/empty/.rustine-added"));
    assert!(back(&m) && !d.there("mk/new") && !d.there("mk/old/sub") && !d.there("mk/old/empty/.rustine-added") && d.there("mk/old/empty"));
    // Un fichier de l'utilisateur garde son dossier ; il ne reste aucune note.
    assert!(go(&m));
    d.put("mk/new/a/mine", &[1]);
    assert!(back(&m) && d.there("mk/new/a/mine") && !d.there("mk/new/a/b") && !d.there("mk/new/c") && !d.there("mk/new/.rustine-added"));
    std::fs::remove_dir_all(d.at("mk/new")).unwrap();
    // Échec : la note reste, et une seconde restauration termine le travail.
    assert!(go(&m));
    d.put("mk/new/c/2", &[8]);
    assert!(!back(&m) && d.there("mk/new/c/2") && d.there("mk/new/.rustine-added") && !d.there("mk/new/a"));
    d.put("mk/new/c/2", &[7]);
    assert!(back(&m) && !d.there("mk/new"));
    // Deux patchs dans le même dossier : chacun enlève le sien.
    let (one, two) = (modules![f("mk/new/x/1")], modules![f("mk/new/y/2")]);
    assert!(go(&one) && go(&two) && back(&one) && d.there("mk/new/y/2") && !d.there("mk/new/x"));
    assert!(back(&two) && !d.there("mk/new/y") && !d.there("mk/new/.rustine-added"));
    let _ = std::fs::remove_dir_all(d.at("mk/new"));
    // Dossier créé par un déplacement.
    d.put("mk/f", &[1]);
    let mv = modules![moving("mk/f", "mk/new/z/", false)];
    assert!(go(&mv) && d.there("mk/new/z/f") && back(&mv) && d.there("mk/f") && !d.there("mk/new"));
    // Une note trafiquée ne fait rien enlever ailleurs.
    assert!(go(&one));
    d.mkdir("mk/victim");
    d.put("mk/new/.rustine-added", format!("D .\nD x\nF x/1\nD ../victim\nD {}\nF ../f\n", d.at("mk/victim").display()).as_bytes());
    assert!(back(&one) && d.there("mk/victim") && d.there("mk/f") && !d.there("mk/new"));
}

#[test]
fn existing_files() {
    let (d, h) = (Dir::new(), FakeHost::default());
    let go = |m: &[Module]| run(&h, d.path(), m);
    let back = |m: &[Module]| restore(&h, d.path(), m);
    let note = "ex/.rustine-added";
    // Déjà là, identique : il n'est pas à nous, quelle que soit la règle.
    for rule in [IfExists::Ask, IfExists::Overwrite, IfExists::Different] {
        d.put("ex/a.txt", &[7]);
        let (a, own) = (modules![file("ex/a.txt", rule, &[7])], modules![file("ex/own", rule, &[7])]);
        assert!(go(&a) && !d.there("ex/a.txt.bak") && back(&a) && d.there("ex/a.txt"));
        assert!(go(&own) && go(&own) && back(&own) && !d.there("ex/own") && !d.there(note));
    }
    // Garder
    let (skip, new) = (modules![file("ex/a.txt", IfExists::Skip, &[7])], modules![file("ex/n", IfExists::Skip, &[7])]);
    assert!(go(&skip) && back(&skip) && d.there("ex/a.txt"));
    d.put("ex/a.txt", &[1]);
    assert!(go(&skip) && d.get("ex/a.txt") == [1] && back(&skip) && d.get("ex/a.txt") == [1]);
    assert!(go(&new) && go(&new) && d.there("ex/n") && back(&new) && !d.there("ex/n") && !d.there(note));
    // Renommer : une seule copie, même après plusieurs exécutions.
    let rename = modules![file("ex/a.txt", IfExists::Rename, &[7])];
    d.put("ex/a (1).txt", &[2]);
    assert!(go(&rename) && go(&rename) && d.get("ex/a (2).txt") == [7] && !d.there("ex/a (3).txt"));
    assert!(back(&rename) && !d.there("ex/a (2).txt") && d.get("ex/a (1).txt") == [2] && d.get("ex/a.txt") == [1]);
    // Écraser s'il est différent
    let differs = modules![file("ex/a.txt", IfExists::Different, &[7])];
    assert!(go(&differs) && go(&differs) && d.get("ex/a.txt") == [7] && d.get("ex/a.txt.bak") == [1] && !d.there("ex/a.txt.bak2"));
    assert!(back(&differs) && d.get("ex/a.txt") == [1] && !d.there("ex/a.txt.bak") && !d.there(note));
    d.put("ex/a.txt", &[7]);
    assert!(go(&differs) && !d.there("ex/a.txt.bak") && back(&differs) && d.there("ex/a.txt"));
    // Exécuter puis supprimer n'emporte pas le fichier de l'utilisateur.
    let mut tool = AttachedFile { execute: true, delete_after: true, ..file("ex/a.txt", IfExists::Different, &[7]) };
    assert!(go(&modules![tool]) && d.there("ex/a.txt"));
    tool.path = "ex/tool".into();
    assert!(go(&modules![tool]) && !d.there("ex/tool") && !d.there(note));
    // L'ancienne case « écraser ».
    let mut old = file("ex/a.txt", IfExists::Ask, &[9]);
    assert!(!go(&modules![old]));
    old.overwrite = true;
    assert!(go(&modules![old]) && d.get("ex/a.txt") == [9] && back(&modules![old]) && d.get("ex/a.txt") == [7]);

    // Dossier joint
    for (n, b) in [("game", 1), ("same", 5), ("other", 1)] {
        d.put(&format!("fo/app/{n}"), &[b])
    }
    let part = |p: &str, b, executable| FolderFile { path: p.into(), data: vec![b], executable };
    let mut f = AttachedFolder { to: Destination::Target, base: "fo/app/game".into(), ..Default::default() };
    f.files = vec![part("same", 5, false), part("other", 6, false), part("d/e/deep", 7, true), part("new", 8, false)];
    f.empty_folders = vec!["void/in".into()];
    assert!(!go(&modules![f]) && !d.there("fo/app/new") && !d.there("fo/app/d")); // refus : rien d'écrit
    h.overwrite.set(true);
    h.overwrite_questions.set(0);
    assert!(go(&modules![f]) && h.overwrite_questions.get() == 1 && d.get("fo/app/other") == [6] && d.there("fo/app/d/e/deep"));
    assert!(d.there("fo/app/void/in") && !d.there("fo/app/same.bak"));
    assert!(go(&modules![f]) && h.overwrite_questions.get() == 1); // déjà à jour
    assert!(back(&modules![f]) && d.get("fo/app/other") == [1] && d.there("fo/app/same"));
    assert!(["new", "d", "void", ".rustine-added"].iter().all(|n| !d.there(&format!("fo/app/{n}"))));
    (f.path, f.if_exists) = ("mods".into(), IfExists::Skip);
    assert!(go(&modules![f]) && d.there("fo/app/mods/d/e/deep") && back(&modules![f]) && !d.there("fo/app/mods") && d.there("fo/app/game"));
    f.files.push(part("../out", 1, false));
    assert!(!go(&modules![f]) && !d.there("fo/app/out") && !d.there("fo/app/mods"));
}

#[test]
fn loops() {
    let (d, h) = (Dir::new(), FakeHost::default());
    for (n, b) in [("1.x", 1), ("2.x", 5), ("sub/3.x", 1), ("4.y", 1), ("self.x", 1), ("9.x.bak", 1)] {
        d.put(&format!("loop/{n}"), &[b])
    }
    let message = LogMessage { text: "<%f%>".into(), ..Default::default() };
    let mut m = modules![
        finding("loop", "*.x", "f", true),
        message,
        event(EventWhen::Fails, false, 3, false),
        snr("%F%", &[("01", "02", 0)]),
        event(EventWhen::Any, false, 4, true)
    ];
    let p = project(&m);
    let engine = || Engine::new(&h, &p, RunOptions { this: Some(d.at("loop/self.x")), ..options(d.path()) });
    assert!(engine().run()); // 2.x échoue, traité par l'événement
    let bytes = || ["1.x", "2.x", "sub/3.x", "4.y", "self.x"].map(|n| d.get(&format!("loop/{n}"))[0]);
    assert_eq!(bytes(), [2, 5, 2, 1, 1]);
    assert!(h.saw("3 file(s) found") && !h.saw("<%f%>") && h.saw("No more files"));
    assert!(engine().restore() && !d.there("loop/1.x.bak") && d.there("loop/9.x.bak"));
    assert_eq!(bytes(), [1, 5, 1, 1, 1]);
    // Modifié dans la boucle, puis déplacé.
    m.push(moving("loop/1.x", "loop/1.z", false).into());
    assert!(run(&h, d.path(), &m) && d.get("loop/1.z") == [2] && !d.there("loop/1.x"));
    assert!(restore(&h, d.path(), &m) && d.get("loop/1.x") == [1] && !d.there("loop/1.z") && !d.there("loop/1.x.bak"));
    // Un fichier supprimé dans la boucle revient aussi.
    let del = modules![finding("loop", "1.x", "f", false), deleting("%f%")];
    assert!(run(&h, d.path(), &del) && !d.there("loop/1.x") && restore(&h, d.path(), &del) && d.get("loop/1.x") == [1]);
}

#[test]
fn progress() {
    let d = Dir::new();
    for n in ["1.x", "2.x", "3.x"] {
        d.put(&format!("progress/{n}"), &[1])
    }
    let say = |t: &str| LogMessage { text: t.into(), ..Default::default() };
    let m = modules![
        say("start"),
        finding("progress", "*.x", "f", false),
        event(EventWhen::Fails, false, 3, false),
        snr("%f%", &[("01", "02", 0), ("03", "04", 0)]),
        event(EventWhen::Any, false, 3, true),
        say("end")
    ];
    let check = |h: &FakeHost, wanted: &[&str]| {
        let s = h.steps.borrow();
        assert!(s.windows(2).all(|w| w[0].0 <= w[1].0), "{s:?}");
        assert_eq!((s[0].0, s.last().unwrap().0), (0.0, 1.0));
        for w in wanted {
            assert!(s.iter().any(|x| x.1 == *w), "{w} : {s:?}")
        }
    };
    let h = FakeHost::default();
    run(&h, d.path(), &m);
    check(&h, &["Find Next File: 2.x", "Search & Replace Patch: 3.x", "Log Message"]);
    let h = FakeHost::default();
    assert!(restore(&h, d.path(), &m));
    check(&h, &["Search & Replace Patch: 1.x"]);
}

/// Programme et bibliothèque simulés ; la bibliothèque n'apparaît qu'après quelques pas.
struct FakeProcess {
    /// Adresses 0x1000 et suivantes ; bibliothèque à partir de 0x1010.
    mem: Rc<RefCell<Vec<u8>>>,
    late: usize,
    steps: usize,
    life: usize,
}
impl LiveProcess for FakeProcess {
    fn modules(&mut self) -> Vec<Loaded> {
        let mut v = vec![Loaded { name: "app".into(), main: true, base: 0x1000, regions: vec![(0x1000, 8), (0x1008, 8)] }];
        if self.steps >= self.late {
            v.push(Loaded { name: "libx.so.1".into(), main: false, base: 0x1010, regions: vec![(0x1010, 16)] })
        }
        v
    }
    fn read(&mut self, at: u64, out: &mut [u8]) -> bool {
        let at = at as usize - 0x1000;
        self.mem.borrow().get(at..at + out.len()).map(|d| out.copy_from_slice(d)).is_some()
    }
    fn write(&mut self, at: u64, d: &[u8]) -> bool {
        let at = at as usize - 0x1000;
        self.mem.borrow_mut()[at..at + d.len()].copy_from_slice(d);
        true
    }
    fn step(&mut self, _: u64) -> bool {
        self.steps += 1;
        self.steps < self.life
    }
    fn release(&mut self) {}
    fn wait(&mut self) {}
}

#[test]
fn loader() {
    let (d, h) = (Dir::new(), FakeHost::default());
    d.put("app", &[0]);
    let mem = Rc::new(RefCell::new(vec![]));
    let long = |library: &str, address: Option<u64>, search: &str, replace: &str, nth, late, life, timeout| {
        *mem.borrow_mut() = (0..32).collect();
        mem.borrow_mut()[20] = 7;
        h.clear();
        *h.process.borrow_mut() = Some(Box::new(FakeProcess { mem: mem.clone(), late, steps: 0, life }));
        let (library, search, replace) = (library.into(), search.into(), replace.into());
        let e = LoaderEntry { library, use_address: address.is_some(), address: address.unwrap_or(0), search, replace, nth };
        run(&h, d.path(), &modules![Loader { target: "app".into(), timeout, entries: vec![e], ..Default::default() }])
    };
    let go = |address, search, replace, nth| long("", address, search, replace, nth, 0, 1000, 0);
    let at = |i: usize| mem.borrow()[i];
    assert!(go(None, "07 08 ??", "?? AA", 0) && (at(7), at(8), at(9)) == (7, 0xAA, 9)); // à cheval sur deux régions
    assert!(go(Some(3), "03 ??", "?? BB", 0) && (at(3), at(4)) == (3, 0xBB));
    assert!(go(Some(3), "", "CC", 0) && at(3) == 0xCC);
    assert!(!go(Some(3), "04", "CC", 0) && at(3) == 3 && h.saw("wrong bytes"));
    assert!(!go(Some(0x1000), "04", "CC", 0) && h.saw("invalid address"));
    assert!(!go(None, "14 15", "00", 0)); // dans la bibliothèque, pas dans le programme
    assert!(long("libx.so*", None, "15", "00", 0, 3, 1000, 5) && at(21) == 0);
    assert!(!long("libz.so", None, "15", "00", 0, 0, 1000, 0) && h.saw("library not loaded"));
    assert!(!long("libz.so", None, "15", "00", 0, 0, 3, 5) && h.saw("ended before"));
    assert!(go(None, "FF", "05", 0) && h.saw("already patched"));
    assert!(!go(None, "05", "EE", 2) && at(5) == 5);
    assert!(!run(&h, d.path(), &modules![Loader { target: "app".into(), ..Default::default() }])); // lancement impossible
}
