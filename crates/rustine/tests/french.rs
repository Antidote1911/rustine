//! Dans son propre processus : la langue est commune à tout le programme.

use eframe::egui::vec2;
use egui_kittest::{Harness, kittest::Queryable};
use rustine::settings::{Folders, Settings};
use rustine::ui::Studio;

#[test]
fn language_and_theme_change_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let f = Folders { config: dir.path().join("c"), data: dir.path().join("d") };
    Settings { french: false, welcome: true, ..Default::default() }.save(&f.settings());
    let s = Studio::new(f.clone(), None);
    let mut h = Harness::builder().with_size(vec2(1500.0, 900.0)).build_ui_state(|ui, s: &mut Studio| s.frame(ui), s);
    h.run_steps(4);
    assert!(h.query_all_by_label("Create Patch").next().is_some() && h.query_all_by_label("Welcome").count() > 1);
    let settings = &mut h.state_mut().cx.settings;
    (settings.light, settings.french) = (true, true);
    h.run_steps(4);
    assert!(h.query_all_by_label("Créer le patch").next().is_some() && !h.ctx.global_style().visuals.dark_mode);
    let kept = Settings::load(&f.settings());
    assert!(kept.french && kept.light)
}
