//! Images comparées, pixel par pixel, à celles de Nopi : NOPI_FRAMES=… cargo test --release --test nopi

use rustine_core::messages::Language;
use rustine_core::model::*;
use rustine_core::payload::serialize;
use rustine_core::skin::*;
use rustine_render::{Pointer, Preview};
use std::io::Write;
use std::process::{Command, Stdio};

enum Do {
    Frame(f64),
    Language(usize),
    Disable(bool),
    Progress(f64),
    Move(i32, i32),
    Click(i32, i32),
}
use Do::*;

fn info(skin: Skin) -> PatchInfo {
    PatchInfo {
        caption: "Un patch d'essai".into(),
        application: "Mon jeu 1.0".into(),
        url: "https://example.org/une/page/assez/longue/pour/etre/coupee/quelque/part.html".into(),
        author: "Équipe « ß »".into(),
        date: "2026-12-23".into(),
        release_info: "Première ligne\n\n  +----+  dessin\n  | é♪ |\nUne très longue ligne qui doit être coupée aux espaces, unmotbeaucouptroplongpourtenirsurunelignemêmeentière, puis\tune tabulation.\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12".into(),
        about: "À propos\n\nde ce patch".into(),
        scroll_text: "Un texte qui défile — avec des accents éàü ♪ et une fin...".into(),
        music: vec![1],
        skin,
        ..Default::default()
    }
}

/// Nombre de points différents, et plus grand écart d'une composante.
fn compare(name: &str, info: PatchInfo, script: &[Do]) -> (usize, u32) {
    let tool = std::env::var("NOPI_FRAMES").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (data, out) = (dir.path().join("p"), dir.path().join("raw"));
    std::fs::write(&data, serialize(&Project { info: info.clone(), modules: vec![] })).unwrap();
    let mut lines = String::from("l 1\n");
    let mut p = Preview::new(&info);
    p.set_language(Some(Language::English));
    let mut ours: Vec<u32> = vec![];
    for d in script {
        match *d {
            Frame(t) => {
                lines += &format!("f {t}\n");
                ours.extend(p.frame(t))
            }
            Language(l) => {
                lines += &format!("l {}\n", l + 1);
                p.set_language(Some(rustine_core::messages::Language::ALL[l]));
            }
            Disable(b) => {
                lines += &format!("d {}\n", u8::from(b));
                p.disable_buttons(b)
            }
            Progress(x) => {
                lines += &format!("p {x}\n");
                p.show_progress(x)
            }
            Move(x, y) => {
                lines += &format!("m {x} {y}\n");
                p.interact(x, y, Pointer::Move);
            }
            Click(x, y) => {
                lines += &format!("c {x} {y}\n");
                for e in [Pointer::Move, Pointer::Press, Pointer::Release] {
                    p.interact(x, y, e);
                }
            }
        }
    }
    let mut c = Command::new(tool).args([&data, &out]).stdin(Stdio::piped()).spawn().unwrap();
    c.stdin.take().unwrap().write_all(lines.as_bytes()).unwrap();
    assert!(c.wait().unwrap().success());
    let raw = std::fs::read(&out).unwrap();
    let theirs: Vec<u32> = raw.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
    assert_eq!(theirs.len(), ours.len());
    let (mut n, mut worst) = (0, 0);
    for (a, b) in theirs.iter().zip(&ours).filter(|(a, b)| a != b) {
        n += 1;
        worst = (0..3).map(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255)).max().unwrap().max(worst)
    }
    let w = p.size().0;
    if n > 0 {
        println!("{name} : {n} points sur {} diffèrent, écart maximal {worst}", ours.len());
        if let Ok(to) = std::env::var("NOPI_SAVE") {
            for (who, px) in [("nopi", &theirs), ("rustine", &ours)] {
                let rgb: Vec<u8> = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
                let head = format!("P6 {w} {} 255\n", px.len() as i32 / w);
                std::fs::write(format!("{to}/{name}-{who}.ppm"), [head.as_bytes(), &rgb].concat()).unwrap()
            }
        }
    }

    (n, worst)
}

#[test]
fn same_pixels() {
    if std::env::var("NOPI_FRAMES").is_err() {
        return eprintln!("NOPI_FRAMES absent : test ignoré");
    }
    let mut bad = 0;
    let mut check = |name: &str, info, script: &[Do]| {
        let (n, worst) = compare(name, info, script);
        bad += usize::from(worst > 1 || n > 200)
    };
    let times = || [0.0, 0.37, 5.2, 61.9, 4000.5].map(Frame);
    for (i, preset) in PRESET_NAMES.iter().enumerate() {
        let s = Skin::preset(i);
        let b = |k: i32| {
            let b = &s.buttons;
            if buttons_in_column(b) { (b.x + 20, b.y + k * b.h / 4 + 5) } else { (b.x + k * b.w / 4 + 12, b.y + 8) }
        };
        let click = |k| Click(b(k).0, b(k).1);
        let mut script: Vec<Do> = times().into();
        script.extend([Move(b(0).0, b(0).1), Frame(1.0), click(1), Frame(1.1), Move(-1, -1), Language(1), Frame(1.2), Language(0)]);
        let (w, h) = (s.width as i32, s.height as i32);
        script.extend((0..40).map(|y| Click(w / 2 - 60, h / 2 + y * 6))); // « Oui »
        script.extend([1.3, 2.0, 3.1, 9.0].map(Frame));
        script.extend([click(2), Frame(9.1), Click(w / 2, h / 2 + 30), click(0), Frame(9.2), Frame(10.4), Disable(true), Frame(10.5)]);
        script.extend((0..4).flat_map(|l| [Language(l), Frame(11.0)]));
        script.extend([Progress(0.4), Frame(12.0)]);
        check(preset, info(s), &script)
    }
    for (i, name) in EFFECT_NAMES.iter().enumerate() {
        for modern in [false, true] {
            let mut s = Skin { effect: Effect::from_index(i), modern, ..Default::default() };
            (s.radius, s.shadow, s.angle) = (6, 40, if modern { 30 } else { 90 });
            check(&format!("{name}-{modern}"), info(s), &times())
        }
    }
    // Images, calques, dégradé, police importée, boutons réglés.
    let picture =
        |w: i32, h: i32| pack_image(&Pixels { w, h, px: (0..w * h).map(|i| (i as u32).wrapping_mul(0x01020305) | 0x40000000).collect() });
    let mut s = Skin::preset(4);
    (s.background, s.logo_image, s.image_a, s.light) = (picture(200, 90), picture(60, 100), picture(31, 17), 70);
    s.copy_a = Block { x: 30, y: 300, w: 80, h: 50, hidden: false };
    s.extra_layers = vec![ImageLayer { area: Block { x: 200, y: 20, w: 150, h: 150, hidden: false }, pixels: picture(10, 10) }];
    s.order = vec![8, 0, 5, 3, 2, 4, 1, 7];
    s.glyphs = (0..209 * 256u32).map(|i| (i * 7 % 256) as u8).collect();
    s.scroller.hidden = false;
    (s.primary.label, s.primary.icon, s.restore.color, s.about.width, s.exit.height) = ("Go".into(), "▶".into(), 0xFF0000, 70, 24);
    (s.primary_states.hover, s.restore_states.disabled) = (0x00FF00, 0x0000FF);
    let script = || vec![Frame(0.5), Move(60, 436), Frame(0.6), Disable(true), Frame(0.7), Progress(1.0), Frame(0.8)];
    check("images", info(s.clone()), &script());
    s.gradient_over_image = true;
    s.stops =
        vec![GradientStop { position: 30, color: 0xFF8800, opacity: 40 }, GradientStop { position: 70, color: 0x2200FF, opacity: 90 }];
    (s.angle, s.start_opacity) = (200, 30);
    check("gradient", info(s), &script());
    for (i, style) in [ProgressStyle::Solid, ProgressStyle::Striped, ProgressStyle::Segments].into_iter().enumerate() {
        for text in [ProgressText::None, ProgressText::Operation, ProgressText::Percent] {
            let mut s = Skin::preset(3 * i);
            s.progress = ProgressLook { style, text, top: i == 1, height: 5 + 8 * i as u32, fill: 0x33AA44, ..Default::default() };
            check(
                &format!("barre-{i}-{text:?}"),
                info(s),
                &[0.0, 0.07, 0.5, 1.0].iter().flat_map(|&p| [Progress(p), Frame(3.3)]).collect::<Vec<_>>(),
            )
        }
    }
    assert_eq!(bad, 0);
}
