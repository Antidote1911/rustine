//! Musique du patch : un module, son fondu quand on la coupe, et de quoi dessiner l'oscilloscope.

mod output;
pub mod tracker;

pub use output::Output;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tracker::Player;

pub const RATE: u32 = 44100;
/// Échantillons gardés pour l'oscilloscope.
pub const SCOPE: usize = 512;

/// Ce que joue une sortie : trames stéréo de 16 bits, demandées depuis son propre fil.
pub trait Source: Send + Sync {
    fn render(&self, out: &mut [i16]);
}

pub struct Music {
    title: String,
    enabled: AtomicBool,
    player: Mutex<(Player, f32)>, // et le volume du fondu
    scope: Mutex<([f32; SCOPE], usize)>,
}

fn sample(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

impl Music {
    pub fn new(data: &[u8]) -> Option<Self> {
        let player = Player::new(data, RATE)?;
        Some(Self {
            title: player.title().into(),
            enabled: AtomicBool::new(true),
            player: Mutex::new((player, 0.0)),
            scope: Mutex::new(([0.0; SCOPE], 0)),
        })
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn enable(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed)
    }
    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }
    /// Dernières valeurs jouées, de -1 à 1.
    pub fn scope(&self) -> Vec<f32> {
        let s = self.scope.lock().unwrap();
        let (new, old) = s.0.split_at(s.1);
        [old, new].concat()
    }
}

impl Source for Music {
    fn render(&self, out: &mut [i16]) {
        let on = self.enabled();
        let step = 1.0 / (0.15 * RATE as f32);
        {
            let (player, gain) = &mut *self.player.lock().unwrap();
            if !on && *gain <= 0.0 {
                out.fill(0)
            } else {
                for frame in out.as_chunks_mut::<2>().0 {
                    *gain = (*gain + if on { step } else { -step }).clamp(0.0, 1.0);
                    *frame = player.next_frame().map(|v| sample(v * *gain))
                }
            }
        }
        let (scope, at) = &mut *self.scope.lock().unwrap();
        for f in out.as_chunks::<2>().0 {
            scope[*at] = (i32::from(f[0]) + i32::from(f[1])) as f32 / 65536.0;
            *at = (*at + 1) % SCOPE
        }
    }
}

/// Morceau entier, jusqu'à sa boucle ou vingt minutes : trames stéréo de 16 bits.
pub fn decode(data: &[u8]) -> Option<Vec<i16>> {
    let mut p = Player::new(data, RATE)?;
    let mut out = vec![];
    while p.loop_count() == 0 && out.len() < RATE as usize * 2 * 60 * 20 {
        for _ in 0..512 {
            out.extend(p.next_frame().map(sample))
        }
    }
    Some(out)
}
