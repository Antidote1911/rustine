//! Son comparé, échantillon par échantillon, à celui de libxm : RUSTINE_XM=… cargo test --release --test libxm
//! L'outil lit « module sortie secondes » et écrit des flottants stéréo ; il échoue si le module n'est pas valable.

use rustine_music::tracker::Player;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Dice(u32);
impl Dice {
    fn roll(&mut self, n: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) % n
    }
    fn byte(&mut self, n: u32) -> u8 {
        self.roll(n) as u8
    }
    fn chance(&mut self, percent: u32) -> bool {
        self.roll(100) < percent
    }
}

fn xm(d: &mut Dice) -> Vec<u8> {
    let (channels, patterns, instruments) = (1 + d.roll(6), 1 + d.roll(3), 1 + d.roll(4));
    let mut o = b"Extended Module: ".to_vec();
    o.extend([b'a'; 20]);
    o.push(0x1A);
    o.extend([b'b'; 20]);
    o.extend([4, 1]);
    o.extend(276u32.to_le_bytes());
    let orders = 1 + d.roll(4);
    let head = [orders, d.roll(orders), channels, patterns, instruments, d.roll(2), 1 + d.roll(8), 60 + d.roll(190)];
    o.extend(head.iter().flat_map(|&v| (v as u16).to_le_bytes()));
    o.extend((0..256).map(|_| d.byte(patterns + 1)));
    for _ in 0..patterns {
        let rows = 1 + d.roll(64);
        let mut data = vec![];
        for _ in 0..rows * channels {
            let effect =
                [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 14, 14, 15, 16, 17, 20, 21, 25, 27, 29, 33][d.roll(26) as usize];
            let mut param = d.byte(256);
            if effect == 14 && param >> 4 == 6 && d.chance(80) {
                param = 0x90
            }
            let note = if d.chance(8) { 97 } else { 1 + d.byte(96) };
            let fields = [note, 1 + d.byte(instruments + u32::from(d.0.is_multiple_of(9))), d.byte(256), effect, param];
            if d.chance(20) {
                data.extend(fields);
                continue;
            }
            let mask = d.byte(32);
            data.push(128 | mask);
            data.extend(fields.iter().enumerate().filter(|(i, _)| mask & 1 << i != 0).map(|(_, v)| v))
        }
        o.extend(9u32.to_le_bytes());
        o.push(0);
        o.extend((rows as u16).to_le_bytes());
        o.extend((data.len() as u16).to_le_bytes());
        o.extend(data)
    }
    for _ in 0..instruments {
        let samples = d.byte(4);
        let start = o.len();
        let size: u32 = if samples > 0 { 263 } else { 29 };
        o.extend(size.to_le_bytes());
        o.extend([b'i'; 22]);
        o.extend([0, samples, 0]);
        if samples == 0 {
            continue;
        }
        o.extend(40u32.to_le_bytes());
        o.extend((0..96).map(|_| d.byte(u32::from(samples) + 1)));
        for _ in 0..2 {
            let mut frame = 0u16;
            for _ in 0..12 {
                o.extend(frame.to_le_bytes());
                o.extend((d.roll(66) as u16).to_le_bytes());
                frame += d.roll(20) as u16 + u16::from(!d.chance(2))
            }
        }
        o.extend([d.byte(14), d.byte(14)]);
        o.extend((0..6).map(|_| d.byte(13)));
        o.extend([d.byte(8), d.byte(8), d.byte(4), d.byte(60), d.byte(16), d.byte(64)]);
        o.extend((d.roll(4096) as u16).to_le_bytes());
        o.resize(start + size as usize, 0);
        let mut sizes = vec![];
        for _ in 0..samples {
            let length = d.roll(6000) & !1;
            let from = d.roll(length + 2) & !1;
            o.extend(length.to_le_bytes());
            o.extend(from.to_le_bytes());
            o.extend((d.roll(length + 2 - from.min(length)) & !1).to_le_bytes());
            let flags = d.byte(4) | if d.chance(50) { 16 } else { 0 };
            o.extend([d.byte(66), d.byte(256), flags, d.byte(256), (d.roll(60) as u8).wrapping_sub(30), 0]);
            o.extend([b's'; 22]);
            sizes.push(length)
        }
        for s in sizes {
            o.extend((0..s).map(|_| d.byte(40).wrapping_sub(20)))
        }
    }
    o
}

fn protracker(d: &mut Dice) -> Vec<u8> {
    let (tag, channels) = [(b"M.K.", 4), (b"6CHN", 6), (b"12CH", 12), (b"FLT8", 8), (b"TDZ3", 3), (b"OCTA", 8)][d.roll(6) as usize];
    let mut o = [b'm'; 20].to_vec();
    let mut total = 0;
    for _ in 0..31 {
        let length = d.roll(2000);
        let from = d.roll(length + 1);
        total += length * 2;
        o.extend([0; 22]);
        o.extend((length as u16).to_be_bytes());
        o.extend([d.byte(16), d.byte(66)]);
        o.extend((from as u16).to_be_bytes());
        o.extend((d.roll(length + 2 - from) as u16).to_be_bytes())
    }
    let patterns = 1 + d.roll(3);
    o.extend([1 + d.byte(8), d.byte(12)]);
    o.extend((0..128).map(|_| d.byte(patterns)));
    o.extend(tag);
    let real = if tag == b"FLT8" { 4 } else { 1 };
    for _ in 0..patterns * 64 * channels * real {
        let period = if d.chance(60) { 0 } else { 50 + d.roll(1700) };
        let instrument = if d.chance(60) { 0 } else { d.roll(32) };
        let mut x = instrument >> 4 << 28 | period << 16 | (instrument & 15) << 12 | d.roll(4096);
        if x & 0xFF0 == 0xE60 && d.chance(80) {
            x &= !0xFFF
        }
        o.extend(x.to_be_bytes())
    }
    o.extend((0..total).map(|_| d.byte(256)));
    o
}

fn s3m(d: &mut Dice) -> Vec<u8> {
    let (orders, instruments, patterns) = (2 + 2 * d.roll(3), 1 + d.roll(5), 1 + d.roll(3));
    let mut o = [b's'; 27].to_vec();
    o.extend([0, 0x1A, 16, 0, 0]);
    let version = [0x1300, 0x1320][d.roll(2) as usize];
    for v in [orders, instruments, patterns, d.roll(2) * 64, version, 1 + d.roll(2)] {
        o.extend((v as u16).to_le_bytes())
    }
    o.extend(b"SCRM");
    let custom = d.chance(50);
    o.extend([d.byte(65), 1 + d.byte(9), 40 + d.byte(200), d.byte(2) << 7, 0, if custom { 252 } else { 0 }]);
    o.resize(64, 0);
    let channels = 2 + d.roll(6);
    o.extend((0..32).map(|i| if i < channels { (i / 2 + i % 2 * 8) as u8 } else { 255 }));
    // libxm lit hors de sa table pour un canal désactivé : on lui donne les 32 canaux connus ou aucun réglage propre.
    o.extend((0..orders - 1).map(|_| d.byte(patterns)));
    o.push(255);
    let table = o.len();
    o.resize(table + 2 * (instruments + patterns) as usize, 0);
    o.extend((0..32).map(|_| d.byte(64)));
    let align = |o: &mut Vec<u8>| {
        o.resize(o.len().next_multiple_of(16), 0);
        (o.len() / 16) as u32
    };
    let mut places = vec![];
    for _ in 0..instruments {
        let wide = d.chance(40);
        let length = 2 + (d.roll(3000) & !1);
        let data = align(&mut o);
        o.extend((0..length * 2).map(|_| d.byte(256)));
        places.push(align(&mut o));
        o.push(if d.chance(95) { 1 } else { 0 });
        o.extend([0; 12]);
        o.push((data >> 16) as u8);
        o.extend((data as u16).to_le_bytes());
        let from = d.roll(length) & !1;
        for v in [length, from, from + 2 + (d.roll(length - from) & !1)] {
            o.extend(v.to_le_bytes())
        }
        o.extend([d.byte(65), 0, 0, d.byte(2) | if wide { 4 } else { 0 }]);
        o.extend((4000 + d.roll(30000)).to_le_bytes());
        o.resize(o.len() + 44, 0)
    }
    for _ in 0..patterns {
        places.push(align(&mut o));
        let at = o.len();
        o.extend([0, 0]);
        let mut looped = false;
        for _ in 0..64 {
            for c in 0..channels {
                let what = d.byte(8) << 5;
                if what == 0 {
                    continue;
                }
                o.push(what | c as u8);
                if what & 32 != 0 {
                    let note = if d.chance(5) {
                        254
                    } else if d.chance(10) {
                        255
                    } else {
                        d.byte(8) << 4 | d.byte(12)
                    };
                    o.extend([note, d.byte(instruments + 1)])
                }
                if what & 64 != 0 {
                    o.push(d.byte(65))
                }
                if what & 128 != 0 {
                    let effect = d.byte(26);
                    let mut param = d.byte(256);
                    if effect == 19 && (param >> 4 == 0xB || param == 0) {
                        param = if looped { 0x81 } else { 0xB2 };
                        looped = true
                    }
                    o.extend([effect, param])
                }
            }
            o.push(0)
        }
        let size = (o.len() - at) as u16;
        o[at..at + 2].copy_from_slice(&size.to_le_bytes())
    }
    for (i, p) in places.iter().enumerate() {
        o[table + 2 * i..][..2].copy_from_slice(&(*p as u16).to_le_bytes())
    }
    o
}

#[test]
fn same_sound() {
    let Ok(tool) = std::env::var("RUSTINE_XM") else { return eprintln!("RUSTINE_XM absent : test ignoré") };
    let mut modules: Vec<(String, Vec<u8>, u32)> = vec![];
    if let Ok(p) = std::env::var("RUSTINE_SONG") {
        modules.push(("morceau".into(), std::fs::read(p).unwrap(), 240))
    }
    for i in 0..150 {
        modules.push((format!("xm {i}"), xm(&mut Dice(i)), 12));
        modules.push((format!("mod {i}"), protracker(&mut Dice(i)), 12));
        modules.push((format!("s3m {i}"), s3m(&mut Dice(i)), 12))
    }
    if let Ok(dir) = std::env::var("RUSTINE_SAVE") {
        modules.iter().for_each(|(name, data, _)| std::fs::write(format!("{dir}/{name}"), data).unwrap())
    }
    let next = AtomicUsize::new(0);
    let results: Vec<Compared> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..std::thread::available_parallelism().map_or(2, |n| n.get().div_ceil(2)))
            .map(|_| {
                s.spawn(|| {
                    std::iter::from_fn(|| modules.get(next.fetch_add(1, Ordering::Relaxed))).map(|m| compare(&tool, m)).collect::<Vec<_>>()
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().unwrap()).collect()
    });
    let count = |f: fn(&Compared) -> bool| results.iter().filter(|r| f(r)).count();
    let refused = count(|r| matches!(r, Compared::Refused));
    println!(
        "{} audibles, {} silencieux, {refused} refusés par libxm",
        count(|r| matches!(r, Compared::Same(true))),
        count(|r| matches!(r, Compared::Same(false)))
    );
    let bad: Vec<_> = results.iter().filter_map(|r| if let Compared::Different(s) = r { Some(s) } else { None }).collect();
    bad.iter().for_each(|b| println!("{b}"));
    assert!(bad.is_empty() && refused < 30);
}

enum Compared {
    /// Et audible.
    Same(bool),
    Refused,
    Different(String),
}

fn compare(tool: &str, (name, data, seconds): &(String, Vec<u8>, u32)) -> Compared {
    let dir = tempfile::tempdir().unwrap();
    let (input, output) = (dir.path().join("m"), dir.path().join("o"));
    std::fs::write(&input, data).unwrap();
    let ok = Command::new(tool).arg(&input).arg(&output).arg(seconds.to_string()).stderr(std::process::Stdio::null()).status().unwrap();
    let mut player = Player::new(data, 44100);
    if !ok.success() {
        return Compared::Refused;
    }
    let Some(p) = &mut player else { return Compared::Different(format!("{name} : refusé")) };
    let mut peak = 0f32;
    for (n, f) in std::fs::read(&output).unwrap().as_chunks::<8>().0.iter().enumerate() {
        for (v, t) in p.next_frame().iter().zip(f.as_chunks::<4>().0) {
            let t = f32::from_le_bytes(*t);
            peak = peak.max(t.abs());
            if (t - v).abs() > 1e-6 {
                return Compared::Different(format!("{name} : {} à la trame {n}", (t - v).abs()));
            }
        }
    }
    Compared::Same(peak > 0.001)
}

/// Des fichiers abîmés au hasard ne doivent jamais faire planter un patch.
#[test]
fn damaged_modules() {
    let seeds = std::env::var("SEEDS").map_or(120, |s| s.parse().unwrap());
    for seed in 0..seeds {
        let mut d = Dice(seed ^ 0x5555);
        let mut data = [xm, protracker, s3m][seed as usize % 3](&mut d);
        for _ in 0..1 + d.roll(30) {
            let at = d.roll(data.len() as u32) as usize;
            let near = d.roll(1100.min(data.len() as u32)) as usize;
            data[at] = d.byte(256);
            data[near] = d.byte(256)
        }
        if d.chance(30) {
            data.truncate(d.roll(data.len() as u32) as usize)
        }
        if let Some(mut p) = Player::new(&data, 44100) {
            (0..30000).for_each(|_| {
                p.next_frame();
            })
        }
    }
}
