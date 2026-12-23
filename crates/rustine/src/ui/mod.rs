//! La fenêtre du studio.

mod bytes;
mod canvas;
mod commands;
mod forms;
mod kit;
mod look;
mod looks;
mod player;
mod studio;
mod style;
mod time;

pub use canvas::today;
pub use commands::Command;
pub use studio::Studio;

use crate::settings::Folders;
use eframe::egui::{IconData, ViewportBuilder};
use std::path::PathBuf;

/// Ouvre le studio, jusqu'à sa fermeture.
pub fn open(project: Option<PathBuf>) -> Result<(), String> {
    let folders = Folders::of_user();
    let mut window = ViewportBuilder::default()
        .with_app_id("rustine")
        .with_title("Rustine")
        .with_inner_size([1500.0, 880.0])
        .with_min_inner_size([1080.0, 700.0])
        .with_drag_and_drop(true);
    if let Some(i) = crate::icon::load_image(include_bytes!("../../resources/icon.png")) {
        window = window.with_icon(IconData { width: i.width(), height: i.height(), rgba: i.into_raw() })
    }
    let options = eframe::NativeOptions {
        viewport: window,
        persist_window: true,
        persistence_path: Some(folders.config.join("window.ron")),
        ..Default::default()
    };
    eframe::run_native("rustine", options, Box::new(move |_| Ok(Box::new(Studio::new(folders, project.as_deref())))))
        .map_err(|e| e.to_string())
}
