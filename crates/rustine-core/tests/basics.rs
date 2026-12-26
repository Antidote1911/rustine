//! Octets, texte, .reg, formats, apparence.

use rustine_core::binary::*;
use rustine_core::model::*;
use rustine_core::payload::*;
use rustine_core::regfile::*;
use rustine_core::skin::*;
use rustine_core::text::*;
use rustine_core::{Bytes, json};

fn p(s: &str) -> Pattern {
    Pattern::parse(s).unwrap()
}

#[test]
fn patterns() {
    for s in ["2A 45 EB ?? C3", "2a45EB??C3", "0x2A, 0x45,0xEB ** 0xC3", r"\x2A\x45\xEB?\xC3", "2A 45 EB ? C3"] {
        assert_eq!(p(s).to_string(), "2A 45 EB ?? C3")
    }
    for s in ["", " ", "2", "2G", "2A 4", "A? 12", "é"] {
        assert_eq!(Pattern::parse(s), None)
    }
    let mut d = [1, 1, 1, 2, 1, 1];
    assert_eq!(find_pattern(&d, &p("01 01"), 0), [0, 1, 4]);
    assert_eq!(find_pattern(&d, &p("?? 02 ??"), 0), [2]);
    assert!(find_pattern(&[], &p("01"), 0).is_empty() && find_pattern(&d, &p("01 01 01 02 01 01 01"), 0).is_empty());
    assert!(find_pattern(&d, &p("??"), 0).is_empty());
    assert_eq!(search_and_replace(&mut d, &p("01 01"), &p("?? 09"), 2), [1]);
    assert_eq!(d, [1, 1, 9, 2, 1, 1]);
    d = [1, 1, 1, 2, 1, 1];
    assert_eq!(search_and_replace(&mut d, &p("01 01"), &p("?? 09"), 0).len(), 2);
    assert_eq!(d, [1, 9, 1, 2, 1, 9]);
    let (mut s, mut r) = (p("?? 01 02"), p("?? 05"));
    normalize_patterns(&mut s, &mut r);
    assert_eq!((s.to_string().as_str(), r.to_string().as_str()), ("01 02", "05 ??"));
}

#[test]
fn hashes() {
    assert_eq!(crc32(b"123456789"), 0xCBF43926);
    assert_eq!(md5(b""), "D41D8CD98F00B204E9800998ECF8427E");
    assert_eq!(md5(&[b'a'; 64]), "014842D480B571495A4A0363793F7367");
    assert_eq!((parse_hex("0x1F"), parse_hex("0x"), parse_hex("+1"), parse_hex("1 0")), (Some(31), None, None, Some(16)));
}

fn t(find: &str, replace: &str) -> TextEntry {
    TextEntry { find: find.into(), replace: replace.into(), ..Default::default() }
}
fn re(find: &str, replace: &str) -> TextEntry {
    TextEntry { regex: true, ..t(find, replace) }
}
#[track_caller]
fn check(before: &str, e: TextEntry, n: usize, after: &str) {
    let mut s = before.to_string();
    assert_eq!(apply_text(&mut s, &e), Ok(n), "{e:?}");
    assert_eq!(s, after, "{e:?}")
}

#[test]
fn texts() {
    check("a.b axb", t("a.b", "$1"), 1, "$1 axb");
    check("one\r\ntwo\r\n", t("one\ntwo", "x\ny"), 1, "x\r\ny\r\n");
    check("key=abc\nz", TextEntry { multi_wildcard: true, ..t("key=*", "key=1") }, 1, "key=1\nz");
    check("a=b", re(r"(\w+)=(\w+)", "${2}=$1$$"), 1, "b=a$");
    check("a=b", re(r"(?<k>\w+)=", "${k}$k$9:"), 1, "a$k:b");
    check("a\nb", TextEntry { mode: TextMode::InsertBefore, ..re("^", "> ") }, 2, "> a\n> b");
    check("a\r\nb\r\n", TextEntry { mode: TextMode::InsertBefore, ..re("$", ";") }, 3, "a;\r\nb;\r\n;");
    check("été é", TextEntry { whole_word: true, ..t("é", "e") }, 1, "été e");
    check("abab", TextEntry { mode: TextMode::Delete, ..t("ab", "") }, 2, "");
    check("ab", TextEntry { mode: TextMode::InsertAfter, ..t("a", "-") }, 1, "a-b");
    check("ABC é É", TextEntry { case_sensitive: false, ..t("é", "x") }, 2, "ABC x x");
    // Écritures de PCRE2
    check("a \t b", re(r"\h+", "_"), 1, "a_b");
    check("a.b axb", re(r"\Qa.b\E", "_"), 1, "_ axb");
    check("k=1", re(r"k=\K\d", "2"), 1, "k=2");
    check("a[b]&&c", re(r"[][&]", "-"), 4, "a-b---c");
    check("xax", re("a*", "-"), 4, "-x--x-");
    // Comme PCRE2 : résultats relevés avec son moteur
    check("a\nb\n", re("^", ">"), 2, ">a\n>b\n");
    check("a\r\nb\r\n", re("^", ">"), 2, ">a\r\n>b\r\n");
    check("\n\n", re("^$", "x"), 2, "x\nx\n");
    check("", re("^", "x"), 1, "x");
    check("a<b>", re(r"\<", "_"), 1, "a_b>");
    check("aé1_ ", re("[[:alpha:]]+", "-"), 1, "-1_ ");
    check("aé1", re("[[:^alpha:]]+", "-"), 1, "aé-");
    check("aé1_ ", re("[x[:word:]]+", "-"), 1, "- ");
    check("a.,«b", re("[[:punct:]]+", "-"), 1, "a-b");
    check("ab cd", re("[[:<:]]", "<"), 2, "<ab <cd");
    check("ab cd", re("[[:>:]]", ">"), 2, "ab> cd>");
    check("a€b", re(r"\N{U+20AC}", "E"), 1, "aEb");
    check("a\nA\x01b", re(r"\012\o{101}\cA", "-"), 1, "a-b");
    check("a\0b", re(r"\0", "-"), 1, "a-b");
    check("abab", re(r"(ab)\g{1}", "-"), 1, "-");
    check("abab", re(r"(?<n>ab)\k{n}", "-"), 1, "-");
    check("ab c", re("(?<n>a)?(?(n)b|c)", "-"), 2, "- -");
    check("aβ", re(r"\p{^Greek}", "-"), 1, "-β");
    // refusées, plutôt qu'un autre résultat
    for unsupported in [r"\((?:[^()]|(?R))*\)", "(ab)(?1)", "(?|(a)|(b))", "a(*SKIP)(*F)|b", r"\X"] {
        assert!(apply_text(&mut String::new(), &re(unsupported, "")).is_err(), "{unsupported}")
    }
    // test du registre : « $ » aussi devant un saut de ligne final
    assert_eq!(matches_regex("abc\r\n", "c$", true), Ok(true));
    assert_eq!(matches_regex("\n", "^$", true), Ok(true));
    assert_eq!(matches_regex("a\nb", "a$", true), Ok(false));
    assert_eq!(matches_regex("a\nb", "^b", true), Ok(false));
    assert!(apply_text(&mut String::new(), &re("(", "")).is_err());
    assert!(apply_text(&mut String::new(), &t("", "")).is_err());
    let samples: [&[u8]; 7] = [
        b"plain",
        b"\xEF\xBB\xBFa",
        &[0xFF, 0xFE, b'a', 0, 0xE9, 0],
        &[0xFE, 0xFF, 0, b'a'],
        &[b'a', 0xE9, 0x80, 0x81],
        &[0xFF, 0xFE, 0, 0xD8],
        &[0xFF, 0xFE],
    ];
    for b in samples {
        assert_eq!(TextFile::decode(b).encode().unwrap(), b)
    }
    assert_eq!(TextFile::decode(&[0xE9, 0x80]).text, "é€");
    let all: Bytes = (0..=255).collect();
    assert_eq!(TextFile::decode(&all).encode().unwrap(), all);
}

#[test]
fn registry_files() {
    let parse = |s: &str| parse_reg(s, &mut |s| Some(s.into()));
    let ops = parse(
        "REGEDIT4\r\n\r\n[HKEY_CURRENT_USER\\A]\r\n\"s\"=\"C:\\\\x \\\"q\\\"\"\r\n@=dword:0000000a\r\n\"h\"=hex:01,\\\r\n  02\r\n\"e\"=hex(2):41,00\r\n\"d\"=-\r\n[-HKEY_CURRENT_USER\\B]\r\n",
    )
    .unwrap();
    assert_eq!(ops.len(), 7);
    assert_eq!(ops[1].value.text(), "C:\\x \"q\"");
    assert_eq!((ops[2].value.kind, ops[2].name.as_str(), ops[2].value.data.as_slice()), (4, "", &[10, 0, 0, 0][..]));
    assert_eq!((ops[3].value.data.as_slice(), ops[4].value.data.as_slice()), (&[1, 2][..], &[b'A', 0, 0, 0][..]));
    assert_eq!((ops[5].kind, ops[6].kind), (RegKind::DeleteValue, RegKind::DeleteKey));
    for bad in ["[HKLM\\x]", "REGEDIT4\n\"a\"=\"b\"", "REGEDIT4\n[k]\n\"a\"=\"b", "", "REGEDIT4\n[k]\n\"a\"=dword:1ffffffff"] {
        assert!(parse(bad).is_err(), "{bad}")
    }
}

#[test]
fn looks() {
    for (i, name) in PRESET_NAMES.into_iter().enumerate() {
        let a = Skin::preset(i);
        assert_eq!(a.modern, !matches!(name, "Neon" | "Ember" | "Matrix" | "Overdrive"));
        let mut n = a.clone();
        n.normalize();
        assert_eq!(n, a);
        for (w, h) in [(360, 300), (1200, 900), (500, 700), (-5, 99999)] {
            let b = a.resized(w, h);
            for l in 0..BLOCKS {
                let x = b.area(l);
                assert!(x.x >= 0 && x.y >= 0 && x.x + x.w <= b.width as i32 && x.y + x.h <= b.height as i32)
            }
            let all = [&b.title, &b.fields, &b.info, &b.scroller, &b.buttons];
            for (m, p) in all.iter().enumerate() {
                for q in &all[m + 1..] {
                    assert!(p.x >= q.x + q.w || q.x >= p.x + p.w || p.y >= q.y + q.h || q.y >= p.y + p.h, "{i} {w}x{h}")
                }
            }
        }
        assert_eq!(a.resized(a.width as i32, a.height as i32), a);
    }
    let mut wild = Skin { width: 0, height: 4000000000, radius: 999, shadow: 999, padding: 0, button_gap: 999, ..Default::default() };
    wild.info = Block { x: -2000000000, y: 2000000000, w: 2000000000, h: -5, hidden: true };
    wild.buttons = Block::default();
    wild.normalize();
    assert_eq!((wild.radius, wild.shadow, wild.padding, wild.button_gap), (18, 100, 4, 32));
    assert_eq!((wild.width, wild.height, wild.info.hidden, wild.info.x), (MIN_WIDTH as u32, MAX_HEIGHT as u32, false, 0));
}

#[test]
fn preset_images() {
    let image = pack_image(&Pixels { w: 1, h: 1, px: vec![0xFF123456] });
    for i in [5, 7, 8] {
        let mut s = Skin::preset(i);
        assert!(unpack_image(&s.background).is_some());
        assert!(!s.logo.hidden && unpack_image(&s.logo_image).is_some());
        // Chaque image personnalisée suit le projet indépendamment de l'autre.
        s.logo_image = image.clone();
        let plain = s.with_preset(0);
        assert!(plain.background.is_empty());
        assert_eq!(plain.logo_image, image);

        let mut s = Skin::preset(i);
        s.background = image.clone();
        s.light = 72;
        let plain = s.with_preset(0);
        assert!(plain.logo_image.is_empty());
        assert_eq!(plain.background, image);
        assert_eq!(plain.light, 72);
    }
}

#[test]
fn images() {
    let mut r = 1u32;
    let px = (0..97 * 31u32).map(|i| {
        r = r.wrapping_mul(1664525).wrapping_add(1013904223);
        match i % 97 {
            0..30 => 0xFF102030,
            30..60 => 0xFF000000u32.wrapping_add(i * 0x010102),
            _ => r,
        }
    });
    let p = Pixels { w: 97, h: 31, px: px.collect() };
    let q = pack_image(&p);
    assert_eq!(unpack_image(&q).as_ref(), Some(&p));
    for n in (0..q.len() / 2).step_by(7) {
        assert_eq!(unpack_image(&q[..n]), None)
    }
    let one = |w, h, px: &[u32]| scaled(&Pixels { w, h, px: px.to_vec() }, 1, 1).px[0];
    assert_eq!(one(2, 2, &[0xFFFFFFFF, 0xFF000000, 0xFF000000, 0xFFFFFFFF]), 0xFF808080);
    assert_eq!(one(2, 1, &[0xFFFF0000, 0x0000FF00]), 0x80FF0000); // un point transparent ne teinte pas
    assert_eq!(scaled(&p, 300, 200).px.len(), 60000);
}

/// Les versions précédentes du format se terminaient plus tôt.
#[test]
fn older_formats() {
    fn cut(d: &mut Bytes, version: u8, n: usize) {
        d[0] = version;
        let end = d.len() - 8;
        d.drain(end - n..end);
    }
    for modern in [true, false] {
        let mut sample = Project::default();
        let s = &mut sample.info.skin;
        (s.modern, s.bars, s.effect) = (modern, modern, if modern { Effect::Rain } else { Effect::None });
        (s.radius, s.shadow, s.padding, s.button_gap) = (11, 37, 12, 20);
        let style = s.clone();
        let mut d = serialize(&sample);
        assert_eq!(deserialize(&d).unwrap().info.skin, style);
        for (version, n) in [(5, 5 * 4 + 2), (4, 16 + 8 + 8 + 8 + 48 + 12 + 8 + 1), (3, 8 + 8 + 4 + 4 * (8 + 8 + 4 * 3 + 1) + 2 * (17 + 8))]
        {
            cut(&mut d, version, n);
            assert_eq!(deserialize(&d).unwrap().info.skin, style, "v{version}");
        }
        cut(&mut d, 2, 16);
        let v2 = deserialize(&d).unwrap().info.skin;
        assert_eq!((v2.modern, v2.button_gap), (modern, 8));
        cut(&mut d, 1, 1);
        assert_eq!(deserialize(&d).unwrap().info.skin.modern, !modern);
    }
    // La v6 n'avait pas la destination des fichiers joints : trois numéros et un texte vide.
    let a = AttachedFile { path: "x".into(), parameters: "p".into(), ..Default::default() };
    let old = Project { modules: vec![a.into()], ..Default::default() };
    let mut d = serialize(&old);
    d[0] = 6;
    d.truncate(d.len() - 20);
    assert_eq!(deserialize(&d), Some(old));
}

fn everything() -> Project {
    let mut p = Project::default();
    (p.info.caption, p.info.music) = ("é".into(), vec![1, 2, 3]);
    p.modules = (0..MODULE_KEYS.len()).map(|i| Module::new(i).unwrap()).collect();
    let entries = vec![OffsetEntry { offset: 0x1234567890, old_byte: 1, new_byte: 2 }];
    p.modules[3] = OffsetPatch { entries, ..Default::default() }.into();
    p
}

#[test]
fn payloads() {
    let p = everything();
    let bin = serialize(&p);
    assert_eq!(deserialize(&bin).as_ref(), Some(&p));
    for n in 0..bin.len() {
        assert_eq!(deserialize(&bin[..n]), None)
    }
    let mut image = build_executable(&[1, 2, 3], p.clone(), None);
    assert_eq!(deserialize_embedded(&image, None), Some(stripped(p.clone())));
    assert_eq!(deserialize_embedded(&[], None), None);
    *image.last_mut().unwrap() ^= 1;
    assert_eq!(deserialize_embedded(&image, None), None);
    *image.last_mut().unwrap() ^= 1;
    let end = image.len();
    image[end - 16..end - 8].fill(0xFF);
    assert_eq!(deserialize_embedded(&image, None), None);
    let cipher = |d: &mut Bytes| d.iter_mut().for_each(|b| *b ^= 0x5A);
    let image = build_executable(b"stub", p.clone(), Some(&cipher));
    assert_eq!(deserialize_embedded(&image, None), None);
    assert_eq!(deserialize_embedded(&image, Some(&cipher)), Some(stripped(p)));
}

#[test]
fn projects() {
    let p = everything();
    let text = json::project_to_json(&p);
    assert_eq!(json::project_from_json(&text).unwrap(), p);
    assert_eq!(json::project_from_json(b"{}"), Err(json::JsonError::NotAProject));
    assert_eq!(json::project_from_json(br#"{"format":"rustine","version":2}"#), Err(json::JsonError::Newer));
    let unknown = br#"{"format":"rustine","version":1,"modules":[{"module":"zzz"}]}"#;
    assert_eq!(json::project_from_json(unknown), Err(json::JsonError::UnknownModule("zzz".into())));
    // ancien nom du format : le projet s'ouvre, ses variables prennent le nouveau nom
    let renamed = br#"{"format":"nopi","version":1,"modules":[{"module":"logMessage","text":"%NOPI_last_file% %nopi_cmd_var% %x%"}]}"#;
    let renamed = json::project_from_json(renamed).unwrap();
    assert!(matches!(&renamed.modules[0], Module::LogMessage(m) if m.text == "%rustine_last_file% %rustine_cmd_var% %x%"));
    assert!(json::skin_from_json(br#"{"format":"nopi-skin","version":1,"skin":{}}"#).is_some());
    assert!(
        json::is_project_file("a.nopi".as_ref())
            && json::is_skin_file("a.rustineskin".as_ref())
            && !json::is_project_file("a.txt".as_ref())
    );
    let old = json::project_from_json(br#"{"format":"rustine","version":1,"info":{"theme":2}}"#).unwrap().info.skin;
    assert_eq!((old.effect, old.width), (Effect::Rain, 560));
    for (id, accent) in [(5, 0xE2E4E9), (6, 0x05678C), (7, 0xBEA1FF), (8, 0x88FFAB), (9, 0xFFA452)] {
        let legacy = format!(r#"{{"format":"rustine","version":1,"info":{{"theme":{id}}}}}"#);
        assert_eq!(json::project_from_json(legacy.as_bytes()).unwrap().info.skin.accent, accent);
    }
    for i in 0..PRESET_NAMES.len() {
        let s = Skin::preset(i);
        assert_eq!(json::skin_from_json(&json::skin_to_json(&s)), Some(s))
    }
}

#[test]
fn jumps_follow_their_target() {
    let log = |t: &str| -> Module { LogMessage { text: t.into(), ..Default::default() }.into() };
    let back = Event { when: EventWhen::Any, stop: false, steps: 2, backward: true };
    let end = Event { when: EventWhen::Fails, stop: false, steps: 9, backward: false };
    let mut m: Vec<Module> = vec![log("a"), log("b"), end.into(), back.into(), Event::default().into()];
    let to = |m: &[Module], i: usize| match &m[i] {
        Module::Event(e) => event_destination(e, i, m.len()),
        _ => panic!("pas un événement"),
    };
    let targets = jump_targets(&m);
    assert_eq!(targets, [None, None, Some(5), Some(1), None]);
    m.insert(1, log("new")); // inséré avant la cible
    keep_jumps(&mut m, &targets, &[Some(0), None, Some(1), Some(2), Some(3), Some(4)]);
    assert_eq!((to(&m, 4), to(&m, 3)), (2, 6));
    assert!(matches!(&m[5], Module::Event(e) if e.stop));
    let targets = jump_targets(&m);
    m[..5].rotate_right(1); // l'événement passe devant sa cible
    keep_jumps(&mut m, &targets, &[Some(4), Some(0), Some(1), Some(2), Some(3), Some(5)]);
    assert_eq!((to(&m, 0), to(&m, 4)), (3, 6));
    assert!(matches!(&m[0], Module::Event(e) if !e.backward));
    let targets = jump_targets(&m);
    m.remove(3); // cible enlevée : le module suivant
    keep_jumps(&mut m, &targets, &[Some(0), Some(1), Some(2), Some(4), Some(5)]);
    assert_eq!(to(&m, 0), 3);
    // cible enlevée, et plus rien après elle que l'événement
    let mut m: Vec<Module> = vec![log("a"), Event { when: EventWhen::Any, stop: false, steps: 1, backward: true }.into()];
    let targets = jump_targets(&m);
    m.remove(0);
    keep_jumps(&mut m, &targets, &[Some(1)]);
    assert_eq!(to(&m, 0), 1)
}

#[test]
fn jumps_are_checked() {
    let log = || -> Module { LogMessage::default().into() };
    let find = || -> Module { FindNextFile::default().into() };
    let jump = |when, steps, backward| -> Module { Event { when, stop: false, steps, backward }.into() };
    let stop = |when| -> Module { Event { when, ..Default::default() }.into() };
    let found = |m: &[Module]| {
        let f = flow(m);
        (f.blind, f.endless)
    };
    // la boucle de la notice : un fichier après l'autre, jusqu'à l'échec
    let m = [find(), jump(EventWhen::Fails, 9, false), log(), jump(EventWhen::Any, 3, true)];
    assert_eq!(found(&m), (vec![], vec![]));
    // rien ne fait sortir de la boucle
    assert_eq!(found(&[find(), jump(EventWhen::Any, 1, true)]), (vec![], vec![1]));
    assert_eq!(found(&[find(), jump(EventWhen::Any, 0, false)]), (vec![], vec![1]));
    // une sortie qui mène dans une autre boucle sans fin : aucune des deux ne finit
    let m = [find(), jump(EventWhen::Succeeds, 1, true), find(), jump(EventWhen::Any, 1, true)];
    assert_eq!(found(&m), (vec![], vec![1, 3]));
    // un arrêt suffit à sortir
    assert_eq!(found(&[find(), stop(EventWhen::Fails), jump(EventWhen::Any, 2, true)]), (vec![], vec![]));
    // sans résultat, « réussit » saute toujours et « échoue » jamais
    assert_eq!(found(&[log(), jump(EventWhen::Succeeds, 1, true)]), (vec![1], vec![1]));
    assert_eq!(found(&[log(), jump(EventWhen::Fails, 1, true)]), (vec![1], vec![]));
    assert_eq!(found(&[stop(EventWhen::Fails), find(), stop(EventWhen::Fails)]), (vec![0], vec![]));
    // jamais atteint : rien à en dire
    assert_eq!(found(&[find(), stop(EventWhen::Any), jump(EventWhen::Any, 0, true)]), (vec![], vec![]));

    // projet ancien : trop de pas, dans les deux sens
    let steps = |steps, backward| {
        let old = Project { modules: vec![log(), jump(EventWhen::Any, steps, backward), log()], ..Default::default() };
        match &json::project_from_json(&json::project_to_json(&old)).unwrap().modules[1] {
            Module::Event(e) => (e.steps, e.backward, e.stop),
            _ => panic!("pas un événement"),
        }
    };
    assert_eq!(steps(40, false), (2, false, false));
    assert_eq!(steps(u32::MAX, true), (1, true, false));
    assert_eq!(steps(1, false), (1, false, false))
}
