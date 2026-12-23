use super::*;

const LONGEST_SAMPLE: u32 = u32::MAX / 4096;
/// Un module plus gros est abîmé, ou malveillant.
const MOST_DATA: usize = 48 << 20;
const MIN_BPM: u16 = 32;

/// Lecture bornée : au-delà de la fin, des zéros.
#[derive(Clone, Copy)]
struct Source<'a>(&'a [u8]);
impl<'a> Source<'a> {
    fn u8(self, at: u32) -> u8 {
        self.0.get(at as usize).copied().unwrap_or(0)
    }
    fn u16(self, at: u32) -> u16 {
        u16::from_le_bytes([self.u8(at), self.u8(at.wrapping_add(1))])
    }
    fn u16be(self, at: u32) -> u16 {
        self.u16(at).swap_bytes()
    }
    fn u32(self, at: u32) -> u32 {
        u32::from(self.u16(at)) | u32::from(self.u16(at.wrapping_add(2))) << 16
    }
    fn until(self, end: u32) -> Self {
        Self(&self.0[..self.0.len().min(end as usize)])
    }
    fn has(self, at: usize, tag: &[u8]) -> bool {
        self.0.get(at..).is_some_and(|d| d.starts_with(tag))
    }
    /// Texte terminé par un zéro ; seul l'ASCII imprimable est gardé (ces noms sont en CP437).
    fn text(self, at: u32, length: u32) -> String {
        let chars = (0..length).map(|i| self.u8(at + i)).take_while(|&b| b != 0);
        let s: String = chars.map(|b| if (32..127).contains(&b) { char::from(b) } else { ' ' }).collect();
        s.trim_matches(' ').into()
    }
}

/// Longueur utile : ce qui suit la boucle ne sera jamais joué.
fn trimmed(length: u32, loop_start: u32, loop_length: u32, looped: bool) -> u32 {
    if !looped {
        length
    } else if loop_start > length {
        length
    } else if loop_start.wrapping_add(loop_length) > length {
        loop_start
    } else {
        loop_start + loop_length
    }
}

pub(super) fn load(data: &[u8]) -> Option<Module> {
    let d = Source(data);
    let mut m = if d.has(0, b"Extended Module: ") && d.u8(37) == 0x1A && d.u16(58) == 0x0104 {
        xm(d)?
    } else if data.len() >= 96 && d.has(29, b"\x10\0\0") && d.has(44, b"SCRM") {
        s3m(d)?
    } else {
        protracker(d)?
    };
    if m.patterns.is_empty() || m.channels == 0 || m.data.len() > MOST_DATA {
        return None;
    }
    if m.bpm == 0 {
        m.bpm = 125
    }
    clean(&mut m);
    Some(m)
}

/// Simplifie ce que le lecteur n'aura plus à vérifier.
fn clean(m: &mut Module) {
    for row in m.slots.chunks_mut(m.channels) {
        // Seule la dernière commande de tempo d'une ligne compte.
        let (mut tempo, mut bpm) = (false, false);
        for s in row.iter_mut().rev() {
            let seen = match s.effect {
                fx::TEMPO => &mut tempo,
                fx::BPM => &mut bpm,
                _ => continue,
            };
            if std::mem::replace(seen, true) {
                (s.effect, s.param) = (0, 0)
            }
        }
    }
    for s in &mut m.slots {
        match (s.effect, s.param) {
            (fx::JUMP, p) if usize::from(p) >= m.length => s.param = 0,
            (fx::VOLUME | fx::GLOBAL_VOLUME, p) => s.param = p.min(MAX_VOLUME),
            (fx::CUT, 0) => s.effect = fx::VOLUME,
            (fx::DELAY, 0) => s.effect = 0,
            (fx::RETRIGGER, 0) => {
                if s.note == 0 {
                    s.note = RETRIGGER
                }
                s.effect = 0
            }
            // F00 arrête la lecture dans FastTracker : on y voit la fin du morceau.
            (fx::TEMPO | fx::BPM, 0) => (s.effect, s.param) = (fx::JUMP, m.restart),
            _ => {}
        }
        if s.volume == 0xA0 {
            s.volume = 0
        }
    }
}

fn waveform(param: u8) -> u8 {
    [SINE, RAMP_DOWN, SQUARE, RANDOM][usize::from(param & 3)]
}

/// Effets 0 à F des formats XM et MOD.
fn common_effect(s: &mut Slot) {
    if s.effect != 0xE {
        match s.effect {
            0xD => s.param = s.param.wrapping_sub(6 * (s.param >> 4)), // écrit en décimal
            0xF => s.effect = if u16::from(s.param) < MIN_BPM { fx::TEMPO } else { fx::BPM },
            _ => {}
        }
        return;
    }
    let low = s.param & 0xF;
    let controlled = waveform(s.param) | if s.param & 4 != 0 { 128 } else { 0 };
    (s.effect, s.param) = match s.param >> 4 {
        1 => (fx::FINE_PORTA_UP, low),
        2 => (fx::FINE_PORTA_DOWN, low),
        3 => (fx::GLISSANDO, 1),
        4 => (fx::VIBRATO_CONTROL, controlled),
        5 => (fx::FINETUNE, low),
        6 => (fx::PATTERN_LOOP, low),
        7 => (fx::TREMOLO_CONTROL, controlled),
        8 => (fx::CHANNEL_PANNING, low * 0x11),
        9 => (fx::RETRIGGER, low),
        0xA => (fx::FINE_VOLUME_UP, low),
        0xB => (fx::FINE_VOLUME_DOWN, low),
        0xC => (fx::CUT, low),
        0xD => (fx::DELAY, low),
        0xE => (fx::DELAY_PATTERN, low),
        _ => (0, 0),
    }
}

// ---------------------------------------------------------------- FastTracker II

fn xm(d: Source) -> Option<Module> {
    let channels = usize::from(d.u16(68));
    let patterns = usize::from(d.u16(70));
    let instruments = d.u16(72);
    if channels > 255 || patterns > 256 || instruments > 255 {
        return None;
    }
    let mut m = Module::new(channels);
    m.name = d.text(17, 20);
    m.length = usize::from(d.u16(64)).min(ORDERS);
    let restart = usize::from(d.u16(66));
    m.restart = if restart < m.length { restart as u8 } else { 0 };
    m.amiga = d.u16(74) & 1 == 0;
    m.tempo = d.u16(76).min(MIN_BPM - 1) as u8;
    m.bpm = d.u16(78).min(255) as u8;
    for (i, o) in (0..).zip(&mut m.orders) {
        *o = d.u8(80 + i)
    }
    let mut at = 60u32.wrapping_add(d.u32(60));
    for _ in 0..patterns {
        at = xm_pattern(d, &mut m, at)?
    }
    let count = m.patterns.len();
    if m.orders[..m.length].iter().any(|&o| usize::from(o) >= count) {
        // Numéros invalides : tous vers un même motif vide.
        let empty = u8::try_from(count).ok()?;
        m.orders.iter_mut().take(m.length).filter(|o| usize::from(**o) >= count).for_each(|o| *o = empty);
        add_pattern(&mut m, 64)
    }
    for _ in 0..instruments {
        at = xm_instrument(d, &mut m, at)?
    }
    Some(m)
}

fn add_pattern(m: &mut Module, rows: u16) {
    m.patterns.push(Pattern { first: m.slots.len() / m.channels.max(1), rows });
    m.slots.resize(m.slots.len() + usize::from(rows) * m.channels, Slot::default())
}

fn xm_pattern(d: Source, m: &mut Module, at: u32) -> Option<u32> {
    let packed = u32::from(d.u16(at.wrapping_add(7)));
    let rows = d.u16(at.wrapping_add(5));
    let at = at.wrapping_add(d.u32(at));
    if packed == 0 {
        add_pattern(m, 64);
        return Some(at);
    }
    if usize::from(rows) > MAX_ROWS {
        return None;
    }
    let first = m.slots.len();
    add_pattern(m, rows);
    let end = at.wrapping_add(packed);
    let d = d.until(end);
    let mut p = at;
    for s in &mut m.slots[first..] {
        if p >= end {
            break;
        }
        let mut next = || {
            p = p.wrapping_add(1);
            d.u8(p.wrapping_sub(1))
        };
        let flags = next();
        if flags & 128 != 0 {
            for (bit, field) in [&mut s.note, &mut s.instrument, &mut s.volume, &mut s.effect, &mut s.param].into_iter().enumerate() {
                if flags & 1 << bit != 0 {
                    *field = next()
                }
            }
        } else {
            *s = Slot { note: flags, instrument: next(), volume: next(), effect: next(), param: next() }
        }
        if s.note == 97 {
            s.note = KEY_OFF
        }
        match (s.effect, s.param >> 4) {
            (0..=0xF, _) => {
                common_effect(s);
                // FastTracker ne connaît pas la forme aléatoire.
                if matches!(s.effect, fx::VIBRATO_CONTROL | fx::TREMOLO_CONTROL) && s.param & 127 == RANDOM {
                    s.param = s.param & 128 | SQUARE
                }
            }
            (20, _) if s.param == 0 => (s.note, s.effect) = (KEY_OFF, 0),
            // Ces numéros sont les mêmes une fois chargés.
            (16 | 17 | 20 | 21 | 25 | 27 | 29, _) => {}
            (33, 1) => (s.effect, s.param) = (fx::EXTRA_FINE_PORTA_UP, s.param & 0xF),
            (33, 2) => (s.effect, s.param) = (fx::EXTRA_FINE_PORTA_DOWN, s.param & 0xF),
            _ => (s.effect, s.param) = (0, 0),
        }
    }
    Some(end)
}

fn xm_envelope(d: Source, points: u32, count: u8, [sustain, loop_start, loop_end]: [u8; 3], flags: u8) -> Envelope {
    let mut e = Envelope { count: count.min(12), sustain, loop_start, loop_end, ..Default::default() };
    for (i, p) in (0..).zip(&mut e.points) {
        *p = (d.u16(points + 4 * i), d.u16(points + 4 * i + 2).min(MAX_ENVELOPE.into()) as u8)
    }
    let used = &e.points[..usize::from(e.count)];
    if flags & 1 == 0 || used.len() < 2 || !used.is_sorted_by(|a, b| a.0 < b.0) {
        return Envelope::default();
    }
    if e.loop_end >= e.count || e.loop_end <= e.loop_start || flags & 4 == 0 {
        (e.loop_start, e.loop_end) = (0, 0)
    }
    if e.sustain >= e.count || flags & 2 == 0 {
        e.sustain = 128
    }
    e
}

fn xm_instrument(whole: Source, m: &mut Module, at: u32) -> Option<u32> {
    let end = at.wrapping_add(whole.u32(at));
    let d = whole.until(end); // un en-tête raccourci se complète par des zéros
    let count = u16::from(d.u8(at.wrapping_add(27)));
    let mut ins = Instrument::new(u16::MAX);
    if count == 0 {
        m.instruments.push(ins);
        return Some(end);
    }
    let base = u16::try_from(m.samples.len()).ok()?;
    base.checked_add(count)?;
    let at8 = |n: u32| d.u8(at.wrapping_add(n));
    for (i, s) in (0..).zip(&mut ins.samples) {
        let n = u16::from(at8(33 + i));
        *s = if n < count { base + n } else { u16::MAX }
    }
    ins.volume = xm_envelope(whole, at.wrapping_add(129), at8(225), [at8(227), at8(228), at8(229)], at8(233));
    ins.panning = xm_envelope(whole, at.wrapping_add(177), at8(226), [at8(230), at8(231), at8(232)], at8(234));
    ins.vibrato_type = [SINE, SQUARE, RAMP_DOWN, RAMP_UP].get(usize::from(at8(235))).copied().unwrap_or(SINE);
    (ins.vibrato_sweep, ins.vibrato_depth, ins.vibrato_rate) = (at8(236), at8(237), at8(238));
    ins.fadeout = d.u16(at.wrapping_add(239));
    m.instruments.push(ins);

    let d = whole;
    let mut at = end;
    let mut stored = vec![]; // longueur dans le fichier, et 16 bits
    for _ in 0..count {
        let length = d.u32(at);
        let start = d.u32(at.wrapping_add(4)).min(length);
        let mut looped = d.u32(at.wrapping_add(8));
        if start.wrapping_add(looped) > length {
            looped = 0
        }
        let flags = d.u8(at.wrapping_add(14));
        let wide = flags & 16 != 0;
        let mut s = Sample {
            length: trimmed(length, start, looped, flags & 3 != 0),
            loop_length: if flags & 3 != 0 { looped } else { 0 },
            ping_pong: flags & 2 != 0,
            volume: d.u8(at.wrapping_add(12)).min(MAX_VOLUME),
            panning: d.u8(at.wrapping_add(15)),
            finetune: ((i32::from(d.u8(at.wrapping_add(13)) as i8) + 128) / 8 - 16) as i8,
            relative_note: d.u8(at.wrapping_add(16)) as i8,
            ..Default::default()
        };
        if wide {
            s.length /= 2;
            s.loop_length /= 2
        }
        if s.length > LONGEST_SAMPLE / if s.ping_pong { 2 } else { 1 } {
            return None;
        }
        stored.push((if wide { length / 2 } else { length }, wide));
        m.samples.push(s);
        at = at.wrapping_add(40)
    }
    for (s, (length, wide)) in m.samples[usize::from(base)..].iter_mut().zip(stored) {
        s.start = m.data.len();
        if s.start + s.length as usize > MOST_DATA {
            return None;
        }
        if wide {
            let mut v = 0i16;
            m.data.extend((0..s.length).map(|k| {
                v = v.wrapping_add(d.u16(at.wrapping_add(2 * k)) as i16);
                f32::from(v) / 32768.0
            }));
            at = at.wrapping_add(length.wrapping_mul(2))
        } else {
            let mut v = 0i8;
            m.data.extend((0..s.length).map(|k| {
                v = v.wrapping_add(d.u8(at.wrapping_add(k)) as i8);
                f32::from(v) / 128.0
            }));
            at = at.wrapping_add(length)
        }
    }
    Some(at)
}

// ---------------------------------------------------------------- Amiga : ProTracker et ses variantes

fn protracker(d: Source) -> Option<Module> {
    if d.0.len() < 1084 {
        return None;
    }
    let tag = &d.0[1080..1084];
    let digit = |b: u8| usize::from(b.wrapping_sub(b'0'));
    let channels = match tag {
        b"M.K." | b"M!K!" | b"FLT4" => 4,
        b"CD81" | b"OCTA" | b"OKTA" | b"FLT8" => 8,
        [n @ b'1'..=b'9', b'C', b'H', b'N'] => digit(*n),
        [a @ b'1'..=b'9', b @ b'0'..=b'9', b'C', b'H' | b'N'] => 10 * digit(*a) + digit(*b),
        [b'T', b'D', b'Z', n @ b'1'..=b'9'] => digit(*n),
        _ => return None,
    };
    let mut m = Module::new(channels);
    m.name = d.text(0, 20);
    let mut stored = vec![];
    for i in 0..31u16 {
        let at = 20 + 30 * u32::from(i);
        let word = |n: u32| u32::from(d.u16be(at + n)) * 2;
        let (length, start, looped) = (word(22), word(26), word(28));
        let fine = d.u8(at + 24);
        let mut s = Sample {
            length,
            volume: d.u8(at + 25).min(MAX_VOLUME),
            panning: 128,
            finetune: if fine >= 16 { -16 } else { (fine as i8 - if fine < 8 { 0 } else { 16 }) * 2 },
            ..Default::default()
        };
        if looped > 2 {
            s.length = trimmed(length, start, looped, true);
            s.loop_length = looped.min(s.length)
        }
        stored.push(length);
        m.samples.push(s);
        m.instruments.push(Instrument::new(i))
    }
    m.length = usize::from(d.u8(950)).min(128);
    m.restart = Some(d.u8(951)).filter(|&r| usize::from(r) < m.length).unwrap_or(0);
    m.orders[..128].copy_from_slice(&d.0[952..1080]);
    for (i, p) in m.channel_panning.iter_mut().take(channels).enumerate() {
        *p = if (i >> 1 ^ i) & 1 != 0 { 0xFF } else { 0x01 } // gauche, droite, droite, gauche
    }
    let mut patterns = usize::from(*m.orders[..128].iter().max()?) + 1;
    let half = tag == b"FLT8"; // deux motifs de 4 canaux pour un de 8
    if half {
        patterns = patterns.div_ceil(2);
        m.orders.iter_mut().for_each(|o| *o /= 2)
    }
    let mut at = 1084;
    for _ in 0..patterns {
        let first = m.slots.len();
        add_pattern(&mut m, 64);
        for s in &mut m.slots[first..] {
            *s = mod_slot(d.u32(at).swap_bytes());
            at += 4
        }
        if half {
            let old = m.slots[first..].to_vec();
            for row in 0..64 {
                m.slots[first + 8 * row..][..4].copy_from_slice(&old[4 * row..][..4]);
                m.slots[first + 8 * row + 4..][..4].copy_from_slice(&old[256 + 4 * row..][..4])
            }
        }
    }
    let total: u32 = m.samples.iter().map(|s| s.length).sum();
    if d.0.len() < 1084 + total as usize {
        return None;
    }
    for (s, length) in m.samples.iter_mut().zip(stored) {
        s.start = m.data.len();
        m.data.extend((0..s.length).map(|k| f32::from(d.u8(at + k) as i8) / 128.0));
        at += length
    }
    Some(m)
}

fn mod_slot(x: u32) -> Slot {
    let mut s = Slot {
        instrument: ((x & 0xF0000000) >> 24 | x >> 12 & 0x0F) as u8,
        effect: (x >> 8 & 0x0F) as u8,
        param: x as u8,
        ..Default::default()
    };
    let mut period = x >> 16 & 0x0FFF;
    if period > 0 {
        s.note = 73;
        while period >= 112 {
            period = period.div_ceil(2);
            s.note -= 12
        }
        let below = [106, 100, 94, 89, 84, 79, 75, 70, 66, 63, 59].iter().take_while(|&&p| period < p).count();
        s.note += below as u8
    }
    common_effect(&mut s);
    if s.effect == fx::SAMPLE_OFFSET {
        s.effect = fx::MOD_SAMPLE_OFFSET
    }
    if s.instrument != 0 && s.note == 0 {
        s.note = SWITCH
    }
    if s.param == 0 {
        // ProTracker n'a pas de mémoire pour ces effets.
        s.effect = match s.effect {
            fx::PORTA_UP
            | fx::PORTA_DOWN
            | fx::VOLUME_SLIDE
            | fx::FINE_PORTA_UP
            | fx::FINE_PORTA_DOWN
            | fx::FINE_VOLUME_UP
            | fx::FINE_VOLUME_DOWN => 0,
            fx::VIBRATO_VOLUME => fx::VIBRATO,
            fx::TONE_PORTA_VOLUME => fx::TONE_PORTA,
            e => e,
        }
    }
    match s.effect {
        fx::FINETUNE => s.param ^= 8,
        fx::PANNING => s.effect = fx::CHANNEL_PANNING,
        _ => {}
    }
    s
}

// ---------------------------------------------------------------- Scream Tracker 3

fn s3m(d: Source) -> Option<Module> {
    let orders = u32::from(d.u16(32));
    let (instruments, patterns) = (u32::from(d.u16(34)), u32::from(d.u16(36)));
    if instruments > 255 || patterns > 256 {
        return None;
    }
    // Canal du fichier -> sortie du tracker (0 à 7 : gauche, 8 à 15 : droite) -> notre canal.
    let outputs: [u8; 32] = std::array::from_fn(|i| d.u8(64 + i as u32));
    let mut channels = [None; 16];
    let mut count = 0;
    for &o in outputs.iter().filter(|&&o| o < 16) {
        channels[usize::from(o)].get_or_insert_with(|| {
            count += 1;
            count - 1
        });
    }
    let channel = |i: usize| channels.get(usize::from(outputs[i])).copied().flatten();
    let mut m = Module::new(count);
    m.name = d.text(0, 27);
    m.fast_slides = d.u8(38) & 64 != 0 || d.u16(40) == 0x1300;
    m.global_volume = d.u8(48).min(MAX_VOLUME);
    m.tempo = Some(d.u8(49)).filter(|t| ![0, 255].contains(t)).unwrap_or(6);
    m.bpm = Some(d.u8(50)).filter(|&b| b > 32).unwrap_or(125);
    if d.u8(51) & 128 != 0 {
        let table = 96 + orders + 2 * (instruments + patterns);
        let custom = d.u8(53) == 252;
        for i in 0..32 {
            let Some(c) = channel(i) else { continue };
            let own = d.u8(table + c as u32);
            m.channel_panning[c] = if custom && own & 32 != 0 {
                (own & 0xF) * 0x11
            } else if outputs[i] < 8 {
                0x33
            } else {
                0xCC
            }
        }
    }
    for o in (0..orders.min(256)).map(|i| d.u8(96 + i)).take_while(|&o| o != 255).filter(|&o| o != 254) {
        m.orders[m.length] = o;
        m.length += 1
    }
    let signed = d.u16(42) == 1;
    for i in 0..instruments {
        s3m_instrument(d, &mut m, 16 * u32::from(d.u16(96 + orders + 2 * i)), signed)?
    }
    for i in 0..patterns {
        add_pattern(&mut m, 64);
        let at = 16 * u32::from(d.u16(96 + orders + 2 * (instruments + i)));
        if at > 0 {
            let first = m.slots.len() - 64 * m.channels;
            s3m_pattern(d, &mut m.slots[first..], at, &outputs, &channel);
            s3m_loops(&mut m.slots[first..], count)
        }
    }
    Some(m)
}

fn s3m_instrument(d: Source, m: &mut Module, at: u32, signed: bool) -> Option<()> {
    m.instruments.push(Instrument::new(m.samples.len() as u16));
    let mut s = Sample { start: m.data.len(), ..Default::default() };
    if d.u8(at) == 1 {
        let (length, start) = (d.u32(at + 16), d.u32(at + 20));
        let looped = d.u32(at + 24).wrapping_sub(start);
        let flags = d.u8(at + 31);
        s.length = trimmed(length, start, looped, flags & 1 != 0);
        if flags & 1 != 0 {
            s.loop_length = looped.min(s.length)
        }
        let tune = ((d.u32(at + 32) as f32 / 8363.0).log2() * 192.0) as i16;
        (s.relative_note, s.finetune) = ((tune >> 4) as i8, (tune & 0xF) as i8);
        s.volume = d.u8(at + 28).min(MAX_VOLUME);
        s.panning = 128;
        let wide = flags & 4 != 0;
        if wide {
            s.length /= 2;
            s.loop_length /= 2
        }
        if s.length > LONGEST_SAMPLE || s.start + s.length as usize > MOST_DATA {
            return None;
        }
        let from = 16 * (u32::from(d.u8(at + 13)) << 16 | u32::from(d.u16(at + 14)));
        if wide {
            let flip = if signed { 0 } else { 0x8000 };
            m.data.extend((0..s.length).map(|k| f32::from((d.u16(from + 2 * k) ^ flip) as i16) / 32768.0))
        } else {
            let flip = if signed { 0 } else { 0x80 };
            m.data.extend((0..s.length).map(|k| f32::from((d.u8(from + k) ^ flip) as i8) / 128.0))
        }
    }
    m.samples.push(s);
    Some(())
}

fn s3m_pattern(d: Source, slots: &mut [Slot], at: u32, outputs: &[u8; 32], channel: &dyn Fn(usize) -> Option<usize>) {
    let end = at + u32::from(d.u16(at));
    let mut p = at + 2;
    let mut last = [0u8; 32];
    let count = slots.len() / 64;
    let mut row = 0;
    while p < end && row < 64 {
        let mut next = || {
            p += 1;
            d.u8(p - 1)
        };
        let what = next();
        if what == 0 {
            row += 1;
            continue;
        }
        let from = usize::from(what & 31);
        let mut ignored = Slot::default(); // canal désactivé : lu, puis oublié
        let s = channel(from).map_or(&mut ignored, |c| &mut slots[row * count + c]);
        if what & 32 != 0 {
            (s.note, s.instrument) = (next(), next());
            s.note = match s.note {
                254 => KEY_OFF,
                255 => {
                    if s.instrument != 0 {
                        SWITCH
                    } else {
                        0
                    }
                }
                n => 1 + (n >> 4) * 12 + (n & 0xF), // octave, puis note
            }
        }
        if what & 64 != 0 {
            s.volume = next().wrapping_add(0x10)
        }
        if what & 128 != 0 {
            (s.effect, s.param) = (next(), next());
            if s.param != 0 {
                last[from] = s.param
            }
            s3m_effect(s, last[from], outputs[from] < 8)
        }
    }
}

fn s3m_effect(s: &mut Slot, last: u8, left: bool) {
    let p = s.param;
    // Ceux qui partagent une mémoire commune gardent leur paramètre tel quel.
    let known = match s.effect {
        1 if p > 0 => Some((fx::TEMPO, p)),
        2 => Some((fx::JUMP, p)),
        3 => Some((fx::BREAK, p)),
        20 if p > 32 => Some((fx::BPM, p)),
        22 if p <= MAX_VOLUME => Some((fx::GLOBAL_VOLUME, p)),
        24 if p <= 0x80 => Some((fx::CHANNEL_PANNING, if p == 0x80 { 0xFF } else { p * 2 })),
        7 => Some((fx::TONE_PORTA, p)),
        8 => Some((fx::VIBRATO, p)),
        15 => Some((fx::SAMPLE_OFFSET, p)),
        21 => Some((fx::FINE_VIBRATO, p)),
        4 => Some((fx::S3M_VOLUME_SLIDE, p)),
        11 => Some((fx::S3M_VIBRATO_VOLUME, p)),
        12 => Some((fx::S3M_TONE_PORTA_VOLUME, p)),
        5 => Some((fx::S3M_PORTA_DOWN, p)),
        6 => Some((fx::S3M_PORTA_UP, p)),
        9 => Some((fx::S3M_TREMOR, p)),
        10 => Some((fx::S3M_ARPEGGIO, p)),
        17 => Some((fx::S3M_MULTI_RETRIG, if p >> 4 == 0 { p | 0x80 } else { p })),
        18 => Some((fx::S3M_TREMOLO, p)),
        19 => {
            let p = if p == 0 { last } else { p };
            s.param = p;
            let low = p & 0xF;
            match p >> 4 {
                1 => Some((fx::GLISSANDO, 1)),
                2 => Some((fx::FINETUNE, low)),
                3 => Some((fx::VIBRATO_CONTROL, waveform(p))),
                4 => Some((fx::TREMOLO_CONTROL, waveform(p))),
                8 => Some((fx::CHANNEL_PANNING, low * 0x11)),
                0xA => match low {
                    0 | 2 => Some(if left { 0 } else { 0xFF }),
                    1 | 3 => Some(if left { 0xFF } else { 0 }),
                    4..=7 => Some(0x80),
                    _ => None,
                }
                .map(|v| (fx::CHANNEL_PANNING, v)),
                0xB => Some((fx::PATTERN_LOOP, low)),
                h @ 0xC..=0xE => Some((32 | h, low)), // CUT, DELAY, DELAY_PATTERN
                _ => None,
            }
        }
        _ => None,
    };
    (s.effect, s.param) = known.unwrap_or(if s.param != 0 { (fx::NOP, s.param) } else { (0, 0) })
}

/// Les boucles d'un S3M valent pour tous les canaux : on les récrit dans un canal libre, à la façon de FastTracker.
fn s3m_loops(slots: &mut [Slot], channels: usize) {
    let mut start = 0;
    let mut loops = vec![];
    for (row, line) in slots.chunks_mut(channels.max(1)).enumerate() {
        let mut param = None;
        for s in line.iter_mut().filter(|s| s.effect == fx::PATTERN_LOOP) {
            param = Some(s.param);
            (s.effect, s.param) = (0, 0)
        }
        match param {
            Some(0) => start = row,
            Some(times) => {
                loops.push((start, row, times));
                start = row + 1
            }
            None => {}
        }
    }
    let free = |s: &Slot| s.effect == 0 && s.param == 0;
    for (from, to, times) in loops {
        let (a, b) = (from * channels, to * channels);
        let Some(c) = (0..channels).find(|&c| free(&slots[a + c]) && free(&slots[b + c])) else { continue };
        if from == to {
            (slots[a + c].effect, slots[a + c].param) = (fx::ROW_LOOP, times)
        } else {
            slots[a + c].effect = fx::PATTERN_LOOP;
            (slots[b + c].effect, slots[b + c].param) = (fx::PATTERN_LOOP, times)
        }
    }
}
