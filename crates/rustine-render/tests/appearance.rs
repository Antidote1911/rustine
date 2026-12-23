//! Apparence de la fenêtre, pixel par pixel : porté de test_appearance.cpp.

use rustine_core::messages::Language;
use rustine_core::model::{PatchInfo, Project};
use rustine_core::payload::{deserialize, serialize};
use rustine_core::skin::*;
use rustine_render::{Pointer, Preview, TextField};

fn info() -> PatchInfo {
    PatchInfo {
        application: "Studio".into(),
        caption: "Édition".into(),
        release_info: "À propos de cette version".into(),
        skin: Skin::preset(4),
        ..Default::default()
    }
}
fn render(info: &PatchInfo) -> Vec<u32> {
    Preview::new(info).frame(0.0).iter().map(|p| p & 0xFF_FFFF).collect()
}
fn dot(color: u32) -> Vec<u8> {
    pack_image(&Pixels { w: 1, h: 1, px: vec![0xFF00_0000 | color] })
}

#[test]
fn presets_draw_something() {
    for i in 0..PRESET_NAMES.len() {
        let image = render(&PatchInfo { skin: Skin::preset(i), ..info() });
        assert!(image.iter().any(|p| *p != image[0]), "{i}")
    }
}

#[test]
fn preview_languages() {
    let info = info();
    let width = info.skin.width as usize;
    let original = render(&info);
    let mut demo = Preview::new(&info);
    demo.set_language(Some(Language::English));
    demo.interact(70, 430, Pointer::Press);
    demo.interact(70, 430, Pointer::Release);
    let mut journal = |l| {
        demo.set_language(Some(l));
        let frame = demo.frame(0.0);
        (225..270).flat_map(|y| frame[y * width + 40..y * width + 400].to_vec()).collect::<Vec<_>>()
    };
    let english = journal(Language::English);
    for l in [Language::French, Language::German, Language::Spanish] {
        assert_ne!(journal(l), english)
    }
    assert_eq!(journal(Language::English), english);
    assert_eq!(render(&info), original)
}

#[test]
fn buttons_and_layers() {
    let mut info = info();
    let original = render(&info);
    *info.skin.action_mut(2) =
        ButtonLook { label: "Details".into(), icon: "?".into(), color: 0xFBCE45, width: 80, height: 24, solid: true };
    assert_ne!(render(&info), original);
    let about = Preview::fields(&info).into_iter().find(|f| f.text == TextField::About).unwrap();
    assert_eq!((about.area.w, about.area.h), (80, 24));
    info.skin.locks = layer_bit(BUTTONS);
    assert_eq!(info.skin.resized(400, 310).buttons, info.skin.buttons);

    let at = 110 * info.skin.width as usize + 50;
    *info.skin.area_mut(COPY_A) = block(40, 100, 40, 30);
    *info.skin.pixels_mut(COPY_A) = dot(0xDE1234);
    assert_eq!(render(&info)[at], 0xDE1234);
    info.skin.extra_layers.push(ImageLayer { area: block(40, 100, 40, 30), pixels: dot(0x3256A9) });
    info.skin.order = vec![0, 2, 3, 1, 4, 5, 6, 8, 7];
    assert_eq!(render(&info)[at], 0x3256A9);
    info.skin.order.swap(5, 7);
    assert_eq!(render(&info)[at], 0xDE1234);

    let colors = ButtonColors { hover: 0x448833, pressed: 0x663344, disabled: 0x778899 };
    *info.skin.states_mut(0) = colors.clone();
    let mut demo = Preview::new(&info);
    let at = 430 * info.skin.width as usize + 38;
    demo.interact(70, 430, Pointer::Move);
    assert_eq!(demo.frame(0.0)[at] & 0xFF_FFFF, colors.hover);
    demo.interact(70, 430, Pointer::Press);
    assert_eq!(demo.frame(0.0)[at] & 0xFF_FFFF, colors.pressed);
    demo.disable_buttons(true);
    assert_eq!(demo.frame(0.0)[at] & 0xFF_FFFF, colors.disabled)
}

#[test]
fn progress_bar() {
    let mut info = info();
    let width = info.skin.width as usize;
    info.skin.progress.fill = 0x12AB34;
    info.skin.progress.height = 10;
    let count = |info: &PatchInfo, fraction, rows: std::ops::Range<usize>| {
        let mut demo = Preview::new(info);
        demo.show_progress(fraction);
        demo.frame(0.0)[rows.start * width..rows.end * width].iter().filter(|p| **p & 0xFF_FFFF == 0x12AB34).count()
    };
    // Cadre du journal : y de 210 à 368, marge 14 ; barre sur ses 10 dernières lignes utiles.
    let line = 368 - 14 - 5;
    assert!((241..280).contains(&count(&info, 0.5, line..line + 1)));
    info.skin.progress.style = ProgressStyle::Segments;
    assert!(count(&info, 1.0, line..line + 1) > 400);
    info.skin.progress.hidden = true;
    let height = info.skin.height as usize;
    assert_eq!(count(&info, 0.5, 0..height), 0)
}

#[test]
fn gradient_and_round_trip() {
    let mut info = info();
    let s = &mut info.skin;
    s.angle = 0;
    s.stops = vec![GradientStop { position: 50, color: 0x112233, opacity: 100 }];
    (s.start_opacity, s.end_opacity, s.width) = (0, 100, 601);
    let row = 2 * 601;
    let image = render(&info);
    assert_eq!((image[0], image[row + 300], image[600]), (info.skin.panel, 0x112233, info.skin.bottom));
    let s = &mut info.skin;
    s.background = dot(0xAA55CC);
    s.light = 100;
    s.gradient_over_image = true;
    let image = render(&info);
    assert_eq!((image[0], image[row + 300]), (0xAA55CC, 0x112233));
    let s = &mut info.skin;
    (s.font_size, s.font_weight, s.font_name) = (14, 700, "Test".into());
    s.glyphs = vec![17; 209 * 256];
    let project = Project { info, modules: vec![] };
    assert_eq!(deserialize(&serialize(&project)).unwrap().info.skin, project.info.skin)
}
