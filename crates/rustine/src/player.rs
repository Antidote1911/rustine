//! Lecteur de la musique du projet.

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
    pub fn set_music(&mut self, data: &Bytes) {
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
        let data = data.clone();
        std::thread::spawn(move || {
            let title = rustine_music::Music::new(&data).map(|m| m.title().trim().to_string()).unwrap_or_default();
            let _ = send.send((title, decode(&data).unwrap_or_default()));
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

    /// Prend le morceau dès qu'il est décodé, et suit le volume (0 à 100).
    pub fn update(&mut self, volume: u32) {
        if let Some((title, pcm)) = self.decoding.as_ref().and_then(|r| r.try_recv().ok()) {
            self.decoding = None;
            self.title = title;
            self.track = Arc::new(Track { pcm, ..Default::default() });
            if self.wanted {
                self.play()
            }
        }
        let v = volume as f32;
        self.track.volume.store((v * v / 10_000.0).to_bits(), Ordering::Relaxed)
    }
    pub fn seek(&self, to: usize) {
        self.track.at.store(to.min(self.track.frames()), Ordering::Relaxed)
    }
    pub fn status(&self) -> serde_json::Value {
        let (total, at) = (self.track.frames(), self.track.at.load(Ordering::Relaxed));
        let name = if self.data.is_empty() {
            tr!("no music").to_string()
        } else if self.decoding.is_some() {
            "♪ …".into()
        } else {
            format!("♪ {}", if self.title.is_empty() { tr!("untitled module") } else { &self.title })
        };
        serde_json::json!({
            "name": name, "time": format!("{} / {}", clock(at), clock(total)), "at": at, "total": total,
            "playing": self.playing(), "music": !self.data.is_empty(),
        })
    }
}
