//! Lecteur de la musique du projet.

use super::kit::Cx;
use eframe::egui::*;
use rustine_core::Bytes;
use rustine_music::{Output, RATE, Source, decode};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};

/// Le morceau entier, décodé.
#[derive(Default)]
struct Track {
    pcm: Vec<i16>,
    at: AtomicUsize,
    /// Bits d'un `f32`.
    volume: AtomicU32,
}
impl Track {
    fn frames(&self) -> usize {
        self.pcm.len() / 2
    }
}
impl Source for Track {
    fn render(&self, out: &mut [i16]) {
        let start = self.at.load(Ordering::Relaxed);
        let volume = f32::from_bits(self.volume.load(Ordering::Relaxed));
        let mut at = start;
        for frame in out.as_chunks_mut::<2>().0 {
            if at >= self.frames() {
                at = 0 // en boucle, comme dans le patch
            }
            *frame = [0, 1].map(|c| self.pcm.get(at * 2 + c).map_or(0, |&v| (f32::from(v) * volume) as i16));
            at += 1
        }
        // déplacé entre-temps : la nouvelle position l'emporte
        let _ = self.at.compare_exchange(start, at, Ordering::Relaxed, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct Player {
    data: Bytes,
    title: String,
    track: Arc<Track>,
    decoding: Option<Receiver<(String, Vec<i16>)>>,
    output: Option<Output>,
    /// Joue dès que le décodage est fini.
    wanted: bool,
}

fn clock(frames: usize) -> String {
    let s = frames / RATE as usize;
    format!("{}:{:02}", s / 60, s % 60)
}

impl Player {
    pub fn playing(&self) -> bool {
        self.output.is_some() || self.wanted
    }
    pub fn set_music(&mut self, ctx: &Context, data: &Bytes) {
        if *data == self.data {
            return;
        }
        self.stop();
        (self.data, self.track, self.title, self.decoding) = (data.clone(), Arc::default(), String::new(), None);
        if data.is_empty() {
            return;
        }
        let (send, receive) = channel();
        self.decoding = Some(receive);
        let (data, ctx) = (data.clone(), ctx.clone());
        std::thread::spawn(move || {
            let title = rustine_music::Music::new(&data).map(|m| m.title().trim().to_string()).unwrap_or_default();
            let _ = send.send((title, decode(&data).unwrap_or_default()));
            ctx.request_repaint()
        });
    }
    pub fn play(&mut self) {
        self.wanted = self.decoding.is_some();
        if !self.wanted && self.output.is_none() && self.track.frames() > 0 {
            self.output = Output::start(self.track.clone())
        }
    }
    pub fn pause(&mut self) {
        self.output = None;
        self.wanted = false
    }
    pub fn stop(&mut self) {
        self.pause();
        self.track.at.store(0, Ordering::Relaxed)
    }

    /// Renvoie -1 ou 1 pour le module précédent ou suivant du dossier.
    pub fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) -> i32 {
        if let Some((title, pcm)) = self.decoding.as_ref().and_then(|r| r.try_recv().ok()) {
            self.decoding = None;
            self.title = title;
            self.track = Arc::new(Track { pcm, ..Default::default() });
            if self.wanted {
                self.play()
            }
        }
        let track = self.track.clone();
        let v = cx.settings.volume as f32;
        track.volume.store((v * v / 10_000.0).to_bits(), Ordering::Relaxed);
        let (n, at) = (track.frames(), track.at.load(Ordering::Relaxed));
        ui.horizontal(|ui| {
            let time = format!("{} / {}", clock(at), clock(n));
            let name = if self.data.is_empty() {
                tr!("no music").to_string()
            } else if self.decoding.is_some() {
                "♪ …".into()
            } else {
                format!("♪ {}", if self.title.is_empty() { tr!("untitled module") } else { &self.title })
            };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(time);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(Label::new(name).truncate()))
            })
        });
        let mut step = 0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            if ui.button("⏮").on_hover_text(tr!("previous module in the same folder")).clicked() {
                step = -1
            }
            let (icon, tip) = if self.playing() { ("⏸", "Pause") } else { ("▶", "Play") };
            if ui.add_enabled(!self.data.is_empty(), Button::new(icon)).on_hover_text(tr!(tip)).clicked() {
                if self.playing() { self.pause() } else { self.play() }
            }
            if ui.add_enabled(!self.data.is_empty(), Button::new("⏹")).on_hover_text(tr!("Stop")).clicked() {
                self.stop()
            }
            if ui.button("⏭").on_hover_text(tr!("next module in the same folder")).clicked() {
                step = 1
            }
            ui.spacing_mut().slider_width = (ui.available_width() - 95.0).max(30.0);
            let mut to = at;
            ui.add_enabled_ui(n > 0, |ui| {
                if ui.add(Slider::new(&mut to, 0..=n.max(1)).show_value(false)).accessible_name(tr!("Position")).changed() {
                    track.at.store(to.min(n), Ordering::Relaxed)
                }
            });
            ui.label("🔊");
            ui.spacing_mut().slider_width = 56.0;
            ui.add(Slider::new(&mut cx.settings.volume, 0..=100).show_value(false))
                .accessible_name(tr!("Volume (in this program only)"))
                .on_hover_text(tr!("Volume (in this program only)"))
        });
        step
    }
}
