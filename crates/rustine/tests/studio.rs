//! Ce que fait le studio, sans sa fenêtre.

use rustine::compare::{Rules, generate_patterns, replay};
use rustine::document::{Document, read_project, versions};
use rustine::settings::{Folders, Settings};
use rustine::{build, icon};
use rustine_core::binary::{Image, Pattern, fix_pe_checksum};
use rustine_core::model::{AddrMode, LogMessage, Project};

/// Porté de test_compare.cpp : sur les vrais modèles Linux et Windows.
#[test]
fn compare_executables() {
    for platform in [build::Platform::Linux, build::Platform::Windows] {
        let Some(a) = build::stub(platform) else { panic!("lancez ./build.sh stubs") };
        let im = Image::parse(&a).unwrap();
        assert!(im.x86);
        if im.pe {
            let mut c = a.to_vec();
            c[im.checksum_at..im.checksum_at + 4].fill(0xAA);
            assert!(fix_pe_checksum(&mut c));
            let mut again = c.clone();
            fix_pe_checksum(&mut again);
            assert_eq!(c, again)
        }
        let s = im.sections.iter().find(|s| s.code && s.size >= 4096).unwrap();
        for o in [s.raw + 100, s.raw + s.size / 2, s.raw + s.size - 50] {
            for mode in [AddrMode::Va, AddrMode::Rva] {
                assert_eq!(im.to_offset(im.to_address(o, mode).unwrap(), mode), Some(o))
            }
        }
        let mut b = a.to_vec();
        for k in 1..12 {
            b[(s.raw + s.size * k / 12) as usize] ^= 0x5A
        }
        b[(s.raw + s.size / 2 + 20) as usize] ^= 1; // groupe voisin
        let plain = Rules { memory: false, calls: false, conditional: false, ..Default::default() };
        let cases = [Rules::default(), plain, Rules { min_length: 6, ..Default::default() }];
        for rules in cases {
            let (entries, _) = generate_patterns(&a, &b, &rules).unwrap();
            assert!(replay(&a, &entries) == b, "{platform:?} {rules:?}");
        }

        // Aux positions ci-dessus, le nombre d'adresses dépend de l'éditeur de liens.
        // Sur une copie en mémoire, vérifions exactement les trois types de jokers.
        let mut sample = a.into_owned();
        let at = s.raw as usize;
        let bytes = [
            0xE8, 1, 0, 0, 0, // appel
            0x0F, 0x85, 2, 0, 0, 0, // saut conditionnel
            0x48, 0x8B, 0x05, 3, 0, 0, 0, // lecture relative à RIP
        ];
        sample[at..at + bytes.len()].copy_from_slice(&bytes);
        let mut changed = sample.clone();
        changed[at..at + bytes.len()].fill(0xFF);
        let single = [Rules { calls: true, ..plain }, Rules { conditional: true, ..plain }, Rules { memory: true, ..plain }];
        for rules in cases.into_iter().chain(single) {
            let (entries, _) = generate_patterns(&sample, &changed, &rules).unwrap();
            assert!(replay(&sample, &entries) == changed, "{platform:?} {rules:?}");
            let mut expected = bytes.map(Some);
            for (enabled, range) in [(rules.calls, 1..5), (rules.conditional, 7..11), (rules.memory, 14..18)] {
                if enabled {
                    expected[range].fill(None);
                }
            }
            let pattern = Pattern::parse(&entries[0].search).unwrap();
            assert!(pattern.0.windows(bytes.len()).any(|w| w == expected), "{platform:?} {rules:?} : {pattern}");
        }
    }
    assert!(generate_patterns(b"abc", b"ab", &Rules::default()).is_err());
    assert!(generate_patterns(b"abc", b"abc", &Rules::default()).is_err())
}

#[test]
fn history_and_versions() {
    let dir = tempfile::tempdir().unwrap();
    let folders = Folders { config: dir.path().join("c"), data: dir.path().join("d") };
    let mut d = Document::new(Project::default(), None, false);
    assert!(!d.dirty() && !d.changed("") && !d.undo());
    d.project.info.author = "a".into();
    assert!(d.changed("author"));
    d.project.info.author = "ab".into();
    assert!(d.changed("author"));
    d.end_gesture();
    d.project.info.author = "abc".into();
    d.changed("author");
    assert!(d.undo() && d.project.info.author == "ab" && d.can_redo());
    assert!(d.undo() && d.project.info.author.is_empty() && !d.can_undo() && !d.dirty());
    assert!(d.redo() && d.dirty());

    d.update_recovery(&folders);
    assert_eq!(read_project(&folders.recovery()).unwrap(), d.project);
    let file = dir.path().join("p.rustine");
    d.save(&file, &folders).unwrap();
    d.update_recovery(&folders);
    assert!(!d.dirty() && !folders.recovery().exists() && versions(&folders.versions(&file)).is_empty());
    // La même frappe après un enregistrement ne modifie pas l'étape enregistrée.
    for i in 0..13 {
        d.project.modules.push(LogMessage { text: i.to_string(), ..Default::default() }.into());
        d.changed("suite");
        assert!(d.dirty());
        d.save(&file, &folders).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2))
    }
    let old = versions(&folders.versions(&file));
    assert_eq!(old.len(), 10);
    assert_eq!(read_project(&old[0].0).unwrap().modules.len(), 12);
    assert_eq!(read_project(&file).unwrap(), d.project);
    for i in 0..100 {
        d.project.info.date = i.to_string();
        d.changed("");
    }
    assert!(d.dirty());
    let mut steps = 0;
    while d.undo() {
        steps += 1;
        assert!(d.dirty())
    }
    assert_eq!(steps, 40);

    let mut s = Settings { packer: "x".into(), ..Default::default() };
    (0..12).for_each(|i| s.add_recent(format!("/{i}").as_ref()));
    s.save(&folders.settings());
    assert_eq!(Settings::load(&folders.settings()), s);
    assert_eq!((s.recent.len(), s.recent[0].to_str()), (10, Some("/11")))
}

#[test]
fn icons() {
    let png = include_bytes!("../resources/icon.png");
    let ico = icon::to_ico(png).unwrap();
    assert_eq!(ico[4], 6);
    assert_eq!(icon::pixels48(&ico).len(), 48 * 48 * 4);
    assert_eq!(icon::to_ico(&ico).unwrap()[4], 6);
    assert!(icon::to_ico(include_bytes!("../resources/studio-home.svg")).is_some());
    assert!(icon::to_ico(b"rien").is_none());
    let exe = build::stub(build::Platform::Windows).unwrap().into_owned();
    let changed = icon::set_exe_icon(exe, &ico).unwrap();
    let again = icon::set_exe_icon(changed.clone(), &ico).unwrap();
    assert!(Image::parse(&again).unwrap().sections.len() > Image::parse(&changed).unwrap().sections.len())
}

/// Chaque texte affiché a sa traduction, et chaque traduction sert.
#[test]
fn translations() {
    use rustine::i18n::TEXTS;
    use std::collections::HashSet;
    let keys: HashSet<&str> = TEXTS.iter().map(|t| t.0).collect();
    assert_eq!(keys.len(), TEXTS.len());
    for (en, fr) in TEXTS {
        for n in 1..=4 {
            let mark = format!("%{n}");
            assert_eq!(en.matches(&mark).count(), fr.matches(&mark).count(), "{en}")
        }
    }
    // Chaque texte du code est traduit, et chaque traduction sert.
    let mut code = String::new();
    let mut folders = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))];
    folders.push(concat!(env!("CARGO_MANIFEST_DIR"), "/../rustine-core/src").into());
    folders.push(concat!(env!("CARGO_MANIFEST_DIR"), "/../../studio/src").into());
    while let Some(d) = folders.pop() {
        for p in std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()) {
            if p.is_dir() {
                folders.push(p)
            } else if !p.ends_with("i18n.rs") {
                code += &std::fs::read_to_string(p).unwrap()
            }
        }
    }
    // Rust, puis C++ : T() et les fonctions qui l'appellent sur leur texte.
    let literal =
        regex::Regex::new(r#"(?:\btr!\(|\bT\(|\b(?:note|button|group|media|dock)\(|\bcheck\("\w+", )\s*"((?:[^"\\]|\\.)*)""#).unwrap();
    let plain = |s: &str| s.replace("\\n", "\n").replace("\\\"", "\"").replace("\\\\", "\\");
    let names = ["OpenType", "Linux", "Windows", "PNG", "URL", "...", "CRC32", "MD5"];
    let missing: Vec<String> = literal
        .captures_iter(&code)
        .map(|c| plain(&c[1]))
        .filter(|t| t.chars().any(char::is_alphabetic) && !keys.contains(t.as_str()) && !names.iter().any(|n| t.starts_with(n)))
        .collect();
    assert!(missing.is_empty(), "sans traduction : {missing:#?}");
    let core = [rustine_core::model::MODULE_TITLES, &rustine_core::model::KNOWN_FOLDER_NAMES, &rustine_core::skin::EFFECT_NAMES].concat();
    let fields = ["Application", "Patcher Caption", "Author", "Release Date", "Release Info", "Scrolltext", "About Box Message"];
    let versions: Vec<&str> = rustine_core::model::WINDOWS_VERSIONS.iter().map(|v| v.0).collect();
    let idle: Vec<_> = keys
        .iter()
        .filter(|k| !code.contains(&format!("{k:?}")) && !core.contains(k) && !fields.contains(k) && !versions.contains(k))
        .collect();
    assert!(idle.is_empty(), "jamais utilisées : {idle:#?}")
}

/// Les quinze projets de la notice s'ouvrent, et aucun n'a d'erreur.
#[test]
fn manual_projects() {
    let page = include_str!("../../../docs/manual.html");
    let json = page.split_once("id=\"projects\">").unwrap().1.split_once("</script>").unwrap().0;
    let all: serde_json::Map<String, serde_json::Value> = serde_json::from_str(json).unwrap();
    assert_eq!(all.len(), 15);
    let dir = tempfile::tempdir().unwrap();
    for (name, project) in all {
        let p = dir.path().join(format!("{name}.rustine"));
        std::fs::write(&p, project.to_string()).unwrap();
        let read = read_project(&p).unwrap();
        assert_eq!(read.modules.len(), project["modules"].as_array().unwrap().len(), "{name}");
        let r = rustine::review::review(&read, true, true);
        assert!(r.errors.is_empty(), "{name} : {:?}", r.errors)
    }
}
