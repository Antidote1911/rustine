use super::load::load;
use super::*;

/// Trames de fondu entre une note et la suivante.
const RAMP: usize = 255;
const VOLUME_STEP: f32 = 1.0 / 256.0;
const AMPLIFICATION: f32 = 0.25;
/// Précision de la durée des ticks.
const TICK: u32 = 1 << 13;
/// Précision de la position dans un échantillon.
const STEPS: u32 = 1 << 12;

#[derive(Clone)]
struct Channel {
    instrument: Option<usize>,
    sample: Option<usize>,
    current: Slot,
    position: u32,
    step: u32,
    volumes: [f32; 2],
    targets: [f32; 2],
    frames: usize,
    previous: [f32; RAMP],
    period: u16,
    target_period: u16,
    fadeout: u16,
    autovibrato_ticks: u16,
    volume_frame: u16,
    panning_frame: u16,
    envelope_volume: u8,
    envelope_panning: u8,
    volume: u8,
    volume_offset: i8,
    panning: u8,
    base_panning: u8,
    note: u8,
    finetune: i8,
    next_instrument: u8,
    volume_slide: u8,
    fine_volume_up: u8,
    fine_volume_down: u8,
    global_volume_slide: u8,
    panning_slide: u8,
    porta_up: u8,
    porta_down: u8,
    fine_porta_up: u8,
    fine_porta_down: u8,
    extra_fine_porta_up: u8,
    extra_fine_porta_down: u8,
    glissando: bool,
    glissando_error: i8,
    tone_porta: u8,
    retrig: u8,
    retrig_ticks: u8,
    loop_origin: u8,
    loop_count: u8,
    sample_offset: u8,
    offset_invalid: bool,
    tremolo: u8,
    tremolo_ticks: u8,
    tremolo_control: u8,
    vibrato: u8,
    vibrato_ticks: u8,
    vibrato_offset: i8,
    vibrato_control: u8,
    reset_vibrato: bool,
    autovibrato_offset: i8,
    reset_arpeggio: bool,
    arpeggio: u8,
    tremor: u8,
    tremor_ticks: u8,
    tremor_on: bool,
    /// Mémoire commune des effets S3M.
    shared: u8,
    sustained: bool,
}

/// Glissement de hauteur qui sort des limites : reboucle, s'arrête au bord, ou coupe la note.
#[derive(Clone, Copy)]
enum Slide {
    Wrap,
    Clamp,
    Cut,
}

pub struct Player {
    m: Module,
    channels: Vec<Channel>,
    rate: u32,
    row_loops: Vec<u8>,
    remaining: u32,
    order: usize,
    tick: u8,
    row: u8,
    extra_rows: u8,
    extra_done: u8,
    global_volume: u8,
    tempo: u8,
    bpm: u8,
    breaking: bool,
    jump: Option<u8>,
    jump_row: u8,
    loops: u8,
    random: u32,
}

fn is_off(note: u8) -> bool {
    note & 128 != 0
}
fn remember(memory: &mut u8, value: u8) {
    if value & 0x0F != 0 {
        *memory = *memory & 0xF0 | value & 0x0F
    }
    if value & 0xF0 != 0 {
        *memory = *memory & 0x0F | value & 0xF0
    }
}
/// Glisse vers le haut (chiffre de gauche) ou vers le bas.
fn slide(v: &mut u8, by: u8, max: u8) {
    *v = if by & 0xF0 != 0 { v.saturating_add(by >> 4).min(max) } else { v.saturating_sub(by) }
}
fn lerp(u: f32, v: f32, t: f32) -> f32 {
    u + t * (v - u)
}
fn toward(v: &mut f32, goal: f32) {
    *v = if *v > goal { (*v - VOLUME_STEP).max(goal) } else { (*v + VOLUME_STEP).min(goal) }
}

fn waveform(kind: u8, step: u8, random: &mut u32) -> i8 {
    const SINUS: [i8; 16] = [0, 12, 24, 37, 48, 60, 71, 81, 90, 98, 106, 112, 118, 122, 125, 127];
    match kind & 127 {
        SQUARE => {
            if step < 0x80 {
                i8::MIN
            } else {
                i8::MAX
            }
        }
        RAMP_DOWN => !step as i8,
        RAMP_UP => step as i8,
        RANDOM => {
            *random = random.wrapping_mul(0xD9F5).wrapping_add(1);
            *random as i8
        }
        _ => {
            let s = step >> 2;
            let v = SINUS[usize::from(if s & 0x10 != 0 { 0xF - (s & 0xF) } else { s & 0xF })];
            if s < 0x20 { -v } else { v }
        }
    }
}

impl Envelope {
    fn next(&self, sustained: bool, at: &mut u16) -> u8 {
        let point = |i: u8| self.points[usize::from(i).min(11)];
        if *at == point(self.loop_end).0 && (sustained || self.sustain != self.loop_end) {
            *at = point(self.loop_start).0
        }
        if sustained && self.sustain & 128 == 0 && *at == point(self.sustain).0 {
            return point(self.sustain).1;
        }
        for j in (1..self.count).rev() {
            let (a, b) = (point(j - 1), point(j));
            if *at < a.0 {
                continue;
            }
            let pos = *at;
            *at = at.wrapping_add(1);
            if pos >= b.0 {
                return b.1;
            }
            let (x, y) = (u32::from(pos - a.0), u32::from(b.0 - pos));
            return ((u32::from(b.1) * x + u32::from(a.1) * y) / (x + y)) as u8;
        }
        point(0).1
    }
}

impl Channel {
    fn pitch(&mut self, by: i32, mode: Slide) {
        self.period = self.period.wrapping_add_signed(self.glissando_error.into());
        self.glissando_error = 0;
        self.vibrato_offset = 0;
        let to = i32::from(self.period) + by;
        let out = !(0..=0xFFFF).contains(&to);
        self.period = to as u16;
        match mode {
            Slide::Clamp if out => self.period = if by > 0 { i16::MAX as u16 } else { 1 },
            Slide::Cut if out => self.sample = None,
            _ => {}
        }
    }
    fn set_volume(&mut self, v: u8) {
        self.volume_offset = 0;
        self.volume = v
    }
    fn slide_volume(&mut self, by: u8) {
        self.volume_offset = 0;
        slide(&mut self.volume, by, MAX_VOLUME)
    }
    fn slide_volume_s3m(&mut self) {
        let (x, y) = (self.shared >> 4, self.shared & 0xF);
        self.slide_volume(if x == 0 || y == 0 {
            self.shared
        } else if y == 0xF {
            x << 4
        } else {
            y
        })
    }
    fn do_vibrato(&mut self, random: &mut u32) {
        self.pitch(0, Slide::Wrap);
        let depth = if self.current.effect == fx::FINE_VIBRATO { 0x40 } else { 0x10 };
        let wave = i32::from(waveform(self.vibrato_control, self.vibrato_ticks, random));
        self.vibrato_offset = (wave * i32::from(self.vibrato & 0xF) / depth) as i8;
        self.vibrato_ticks = self.vibrato_ticks.wrapping_add((self.vibrato >> 4) << 2)
    }
    fn do_tremolo(&mut self, param: u8, random: &mut u32) {
        let mut ticks = self.tremolo_ticks;
        if self.tremolo_control & 127 == RAMP_DOWN {
            // Bizarrerie de FastTracker : le vibrato s'en mêle.
            if ticks >= 0x80 {
                ticks = 0x80u8.wrapping_sub(ticks)
            }
            if self.vibrato_ticks >= 0x80 {
                ticks = 0x80u8.wrapping_sub(ticks)
            }
        }
        self.volume_offset = (i32::from(waveform(self.tremolo_control, ticks, random)) * i32::from(param & 0xF) * 4 / 128) as i8;
        self.tremolo_ticks = self.tremolo_ticks.wrapping_add((param >> 4) << 2)
    }
    fn do_tremor(&mut self, param: u8) {
        if self.tremor_ticks == 0 {
            self.tremor_on = !self.tremor_on;
            self.tremor_ticks = if self.tremor_on { param >> 4 } else { param & 0xF }
        } else {
            self.tremor_ticks -= 1
        }
        self.volume_offset = if self.tremor_on { 0 } else { MAX_VOLUME as i8 }
    }
    fn round_to_semitone(&mut self, amiga: bool) {
        self.pitch(0, Slide::Wrap);
        if !amiga {
            let fine = i32::from(self.finetune) * 4;
            let to = (((i32::from(self.period) + fine + 32) & 0xFFC0) - fine) as u16;
            self.glissando_error = (i32::from(self.period) - i32::from(to)) as i8;
            self.period = to
        }
    }
    fn slide_to_target(&mut self, amiga: bool) {
        if self.target_period == 0 || self.period == 0 {
            return;
        }
        let most = 4 * i32::from(self.tone_porta);
        let by = (i32::from(self.target_period) - i32::from(self.period)).clamp(-most, most);
        self.pitch(by, Slide::Wrap);
        if self.glissando {
            self.round_to_semitone(amiga)
        }
    }
    fn restart_instrument(&mut self) {
        self.sustained = true;
        (self.volume_frame, self.panning_frame) = (0, 0);
        (self.retrig_ticks, self.tremor_ticks) = (0, 0);
        self.autovibrato_ticks = 0;
        self.volume_offset = 0;
        if self.vibrato_control & 128 == 0 {
            self.vibrato_ticks = 0
        }
        if self.tremolo_control & 128 == 0 {
            self.tremolo_ticks = 0
        }
    }

    fn next_sample(&mut self, m: &Module) -> f32 {
        let smp = self.sample.map(|s| &m.samples[s]).filter(|_| !self.offset_invalid);
        let ramp = self.frames as f32 / RAMP as f32;
        let end = |s: &Sample| s.length.wrapping_mul(STEPS);
        let Some(s) = smp.filter(|s| s.loop_length != 0 || self.position < end(s)) else {
            return self.previous.get(self.frames).map_or(0.0, |&p| lerp(p, 0.0, ramp));
        };
        if s.loop_length != 0 && self.position >= end(s) {
            // En aller-retour, la boucle compte double : la seconde moitié se lit à l'envers.
            let start = (s.length - s.loop_length) * STEPS;
            self.position = (self.position - start) % (s.loop_length * STEPS * if s.ping_pong { 2 } else { 1 }) + start
        }
        let mut a = self.position / STEPS;
        let t = (self.position % STEPS) as f32 / STEPS as f32;
        let last = a + 1 == s.length;
        let b = if s.ping_pong && s.loop_length != 0 && a >= s.length {
            a = s.length * 2 - 1 - a;
            if a == s.length - s.loop_length { a } else { a - 1 }
        } else if !last {
            a + 1
        } else if s.loop_length != 0 && !s.ping_pong {
            s.length - s.loop_length
        } else {
            a
        };
        let at = |i: u32| m.data.get(s.start + i as usize).copied().unwrap_or(0.0);
        let v = lerp(at(a), at(b), t);
        if let Some(&p) = self.previous.get(self.frames) {
            return lerp(p, v, ramp);
        }
        self.position = self.position.wrapping_add(self.step);
        v
    }
}

impl Player {
    /// Module XM, MOD ou S3M ; `None` : format inconnu, ou fichier inutilisable.
    pub fn new(data: &[u8], rate: u32) -> Option<Self> {
        let m = load(data)?;
        let silent = Channel {
            instrument: None,
            sample: None,
            current: Slot::default(),
            position: 0,
            step: 0,
            volumes: [0.0; 2],
            targets: [0.0; 2],
            frames: 0,
            previous: [0.0; RAMP],
            period: 0,
            target_period: 0,
            fadeout: 0,
            autovibrato_ticks: 0,
            volume_frame: 0,
            panning_frame: 0,
            envelope_volume: 0,
            envelope_panning: 0,
            volume: 0,
            volume_offset: 0,
            panning: 0,
            base_panning: 0,
            note: 0,
            finetune: 0,
            next_instrument: 0,
            volume_slide: 0,
            fine_volume_up: 0,
            fine_volume_down: 0,
            global_volume_slide: 0,
            panning_slide: 0,
            porta_up: 0,
            porta_down: 0,
            fine_porta_up: 0,
            fine_porta_down: 0,
            extra_fine_porta_up: 0,
            extra_fine_porta_down: 0,
            glissando: false,
            glissando_error: 0,
            tone_porta: 0,
            retrig: 0,
            retrig_ticks: 0,
            loop_origin: 0,
            loop_count: 0,
            sample_offset: 0,
            offset_invalid: false,
            tremolo: 0,
            tremolo_ticks: 0,
            tremolo_control: 0,
            vibrato: 0,
            vibrato_ticks: 0,
            vibrato_offset: 0,
            vibrato_control: 0,
            reset_vibrato: false,
            autovibrato_offset: 0,
            reset_arpeggio: false,
            arpeggio: 0,
            tremor: 0,
            tremor_ticks: 0,
            tremor_on: false,
            shared: 0,
            sustained: false,
        };
        Some(Self {
            channels: m.channel_panning[..m.channels].iter().map(|&p| Channel { base_panning: p, ..silent.clone() }).collect(),
            rate,
            row_loops: vec![0; MAX_ROWS * m.length.max(1)],
            remaining: 0,
            order: 0,
            tick: 0,
            row: 0,
            extra_rows: 0,
            extra_done: 0,
            global_volume: m.global_volume,
            tempo: m.tempo,
            bpm: m.bpm,
            breaking: false,
            jump: None,
            jump_row: 0,
            loops: 0,
            random: 0,
            m,
        })
    }

    pub fn title(&self) -> &str {
        &self.m.name
    }
    /// Nombre de fois où le morceau est déjà revenu en arrière.
    pub fn loop_count(&self) -> u8 {
        self.loops
    }

    /// Une trame stéréo.
    pub fn next_frame(&mut self) -> [f32; 2] {
        let late = self.remaining < TICK;
        self.remaining = self.remaining.wrapping_sub(TICK);
        if late {
            self.next_tick()
        }
        let mut out = [0.0; 2];
        for ch in &mut self.channels {
            let v = ch.next_sample(&self.m) * AMPLIFICATION;
            for (k, o) in out.iter_mut().enumerate() {
                *o += v * ch.volumes[k];
                toward(&mut ch.volumes[k], ch.targets[k])
            }
            ch.frames += 1
        }
        out
    }

    fn period(&self, note: i32) -> u16 {
        if self.m.amiga { (32.0 * 856.0 * (note as f32 / (-12.0 * 16.0)).exp2()) as u16 } else { (7680 - note * 4) as u16 }
    }

    fn frequency(&self, ch: &Channel) -> u32 {
        let period = (i32::from(ch.period) - i32::from(ch.vibrato_offset) - i32::from(ch.autovibrato_offset)) as u16;
        if self.m.amiga {
            let mut p = f32::from(period);
            if ch.arpeggio != 0 {
                p = (p * (f32::from(ch.arpeggio) / -12.0).exp2()).max(107.0)
            }
            if p > 0.0 { (4.0 * 7093789.2 / (p * 2.0)) as u32 } else { 0 }
        } else {
            let p = if ch.arpeggio != 0 { period.wrapping_sub(u16::from(ch.arpeggio) * 64).max(1540) } else { period };
            (8363.0 * ((4608.0 - f32::from(p)) / 768.0).exp2()) as u32
        }
    }

    // ---------------------------------------------------------------- notes

    fn trigger_note(&mut self, c: usize) {
        let ch = &mut self.channels[c];
        if ch.sample.is_some() && ch.period != 0 {
            for i in 0..RAMP {
                ch.previous[i] = ch.next_sample(&self.m)
            }
        } else {
            ch.previous = [0.0; RAMP]
        }
        ch.frames = 0;
        let instrument = usize::from(ch.next_instrument).checked_sub(1).filter(|&i| i < self.m.instruments.len());
        let sample = instrument.map(|i| match ch.note {
            0 => 0, // aucune note encore jouée
            n => usize::from(self.m.instruments[i].samples[usize::from(n - 1)]),
        });
        let Some((number, s)) = sample.and_then(|n| Some((n, *self.m.samples.get(n)?))) else {
            (ch.instrument, ch.sample, ch.volume) = (None, None, 0);
            return;
        };
        ch.instrument = instrument;
        let note = i32::from(ch.note) + i32::from(s.relative_note);
        if !(1..120).contains(&note) {
            return;
        }
        ch.sample = Some(number);
        if ch.current.note == SWITCH {
            return;
        }
        ch.finetune = if ch.current.effect == fx::FINETUNE { (i32::from(ch.current.param) * 2 - 16) as i8 } else { s.finetune };
        ch.position = 0;
        ch.offset_invalid = false;
        if matches!(ch.current.effect, fx::SAMPLE_OFFSET | fx::MOD_SAMPLE_OFFSET) {
            if ch.current.param > 0 {
                ch.sample_offset = ch.current.param
            }
            ch.position = u32::from(ch.sample_offset) * 256 * STEPS;
            ch.offset_invalid = ch.current.effect == fx::SAMPLE_OFFSET && ch.position >= s.length.wrapping_mul(STEPS)
        }
        ch.glissando_error = 0;
        ch.vibrato_offset = 0;
        let pitch = 16 * (note - 1) + i32::from(ch.finetune);
        self.channels[c].period = self.period(pitch)
    }

    fn key_off(&mut self, c: usize) {
        let ch = &mut self.channels[c];
        ch.sustained = false;
        if ch.instrument.is_none_or(|i| self.m.instruments[i].volume.count == 0) {
            ch.volume = 0
        }
    }

    /// Hauteur visée par 3xx.
    fn aim(&mut self, c: usize) {
        let ch = &self.channels[c];
        let Some(s) = ch.sample else { return };
        let note = i32::from(ch.current.note) + i32::from(self.m.samples[s].relative_note);
        if (1..120).contains(&note) {
            self.channels[c].target_period = self.period(16 * (note - 1) + i32::from(ch.finetune))
        }
    }

    fn multi_retrig(&mut self, c: usize, param: u8) {
        let ch = &mut self.channels[c];
        let column = ch.current.volume;
        if column != 0 && self.tick == 0 {
            return;
        }
        ch.retrig_ticks = ch.retrig_ticks.wrapping_add(1);
        if ch.retrig_ticks < param & 0xF {
            return;
        }
        ch.retrig_ticks = 0;
        self.trigger_note(c);
        if (0x10..=0x50).contains(&column) {
            return;
        }
        const ADD: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 4, 8, 16, 0, 0];
        const MUL: [u8; 16] = [1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 3, 2];
        let x = usize::from(param >> 4);
        let v = &mut self.channels[c].volume;
        *v = v.wrapping_add(ADD[x]).wrapping_sub(ADD[x ^ 8]).wrapping_mul(MUL[x]) / MUL[x ^ 8];
        *v = if *v > 255 - 16 { 0 } else { (*v).min(MAX_VOLUME) }
    }

    fn arpeggio(&mut self, c: usize, param: u8) {
        let t = self.tempo.wrapping_sub(self.tick);
        let ch = &mut self.channels[c];
        if self.tick == 0 || t == 16 || t < 16 && t.is_multiple_of(3) {
            ch.arpeggio = 0;
            return;
        }
        ch.reset_arpeggio = true;
        ch.round_to_semitone(self.m.amiga);
        ch.arpeggio = if t > 16 || t % 3 == 2 { param & 0xF } else { param >> 4 }
    }

    // ---------------------------------------------------------------- lignes

    fn play_slot(&mut self, c: usize) {
        let s = self.channels[c].current;
        let column = s.volume >> 4;
        if s.instrument != 0 {
            self.channels[c].next_instrument = s.instrument
        }
        if is_off(s.note) {
            self.key_off(c)
        } else if usize::from(s.note) > MAX_NOTE {
            self.trigger_note(c)
        } else if s.note != 0 {
            if matches!(s.effect, fx::TONE_PORTA | fx::TONE_PORTA_VOLUME | fx::S3M_TONE_PORTA_VOLUME) || column == 0xF {
                self.aim(c)
            } else {
                self.channels[c].note = s.note;
                self.trigger_note(c)
            }
        }
        let ch = &mut self.channels[c];
        if s.instrument != 0 {
            if let Some(x) = ch.sample.map(|x| self.m.samples[x]) {
                (ch.volume, ch.panning) = (x.volume, x.panning)
            }
            if !is_off(s.note) {
                ch.restart_instrument()
            }
        }
        match column {
            1..=5 if s.volume <= 0x50 => ch.set_volume(s.volume - 0x10),
            0xC => ch.panning = s.volume << 4,
            _ => {}
        }
        if column == 0xF {
            if s.volume & 0xF != 0 {
                ch.tone_porta = s.volume << 4
            }
        } else if s.effect == fx::TONE_PORTA && s.param > 0 {
            ch.tone_porta = s.param
        }
        if s.param != 0 {
            ch.shared = s.param
        }
        if self.tick == 0 {
            match column {
                8 => ch.slide_volume(s.volume & 0xF),
                9 => ch.slide_volume(s.volume << 4),
                0xA => remember(&mut ch.vibrato, s.volume << 4),
                _ => {}
            }
        }
        let shared = ch.shared;
        let fine = i32::from(shared & 0xF);
        match s.effect {
            fx::VOLUME => ch.set_volume(s.param),
            fx::FINE_VOLUME_UP => {
                if s.param != 0 {
                    ch.fine_volume_up = s.param << 4
                }
                ch.slide_volume(ch.fine_volume_up)
            }
            fx::FINE_VOLUME_DOWN => {
                if s.param != 0 {
                    ch.fine_volume_down = s.param
                }
                ch.slide_volume(ch.fine_volume_down)
            }
            fx::S3M_VOLUME_SLIDE if shared >> 4 == 0xF || shared & 0xF == 0xF || self.m.fast_slides => ch.slide_volume_s3m(),
            fx::PANNING => ch.panning = s.param,
            fx::CHANNEL_PANNING => ch.base_panning = s.param,
            fx::JUMP => {
                self.jump = Some(s.param);
                self.jump_row = 0
            }
            fx::BREAK => {
                self.breaking = true;
                self.jump_row = s.param
            }
            fx::TEMPO => self.tempo = s.param,
            fx::BPM => self.bpm = s.param,
            fx::GLOBAL_VOLUME => self.global_volume = s.param,
            fx::ENVELOPE_POSITION => (ch.volume_frame, ch.panning_frame) = (s.param.into(), s.param.into()),
            fx::MULTI_RETRIG => {
                remember(&mut ch.retrig, s.param);
                let p = ch.retrig;
                self.multi_retrig(c, p)
            }
            fx::S3M_MULTI_RETRIG => self.multi_retrig(c, shared),
            fx::S3M_TREMOR => ch.do_tremor(shared),
            fx::EXTRA_FINE_PORTA_UP => {
                if s.param & 0xF != 0 {
                    ch.extra_fine_porta_up = s.param
                }
                ch.pitch(-i32::from(ch.extra_fine_porta_up), Slide::Clamp)
            }
            fx::EXTRA_FINE_PORTA_DOWN => {
                if s.param != 0 {
                    ch.extra_fine_porta_down = s.param
                }
                ch.pitch(ch.extra_fine_porta_down.into(), Slide::Wrap)
            }
            fx::FINE_PORTA_UP => {
                if s.param != 0 {
                    ch.fine_porta_up = 4 * s.param
                }
                ch.pitch(-i32::from(ch.fine_porta_up), Slide::Clamp)
            }
            fx::FINE_PORTA_DOWN => {
                if s.param != 0 {
                    ch.fine_porta_down = 4 * s.param
                }
                ch.pitch(ch.fine_porta_down.into(), Slide::Wrap)
            }
            fx::S3M_PORTA_UP | fx::S3M_PORTA_DOWN => {
                let sign = if s.effect == fx::S3M_PORTA_UP { -1 } else { 1 };
                match shared >> 4 {
                    0xE => ch.pitch(sign * fine, Slide::Cut),
                    0xF => ch.pitch(sign * fine * 4, Slide::Cut),
                    _ => {}
                }
            }
            fx::GLISSANDO => ch.glissando = s.param != 0,
            fx::VIBRATO_CONTROL => ch.vibrato_control = s.param,
            fx::TREMOLO_CONTROL => ch.tremolo_control = s.param,
            fx::PATTERN_LOOP if s.param == 0 => {
                ch.loop_origin = self.row;
                self.jump_row = self.row // défaut de FastTracker, conservé
            }
            fx::ROW_LOOP | fx::PATTERN_LOOP => {
                if s.effect == fx::ROW_LOOP {
                    ch.loop_origin = self.row
                }
                if s.param == ch.loop_count {
                    ch.loop_count = 0
                } else {
                    ch.loop_count = ch.loop_count.wrapping_add(1);
                    self.jump = Some(self.order as u8);
                    self.jump_row = ch.loop_origin
                }
            }
            fx::DELAY_PATTERN => self.extra_rows = s.param,
            _ => {}
        }
    }

    fn next_order(&mut self) {
        self.order += 1;
        if self.order >= self.m.length {
            self.order = self.m.restart.into()
        }
    }

    fn next_row(&mut self) {
        let jump = self.jump.take();
        if jump.is_some() || self.breaking {
            match jump {
                Some(to) => self.order = to.into(),
                None => self.next_order(),
            }
            self.breaking = false;
            self.row = std::mem::take(&mut self.jump_row)
        }
        let pattern = usize::from(self.m.orders[self.order.min(ORDERS - 1)]).min(self.m.patterns.len() - 1);
        let Pattern { first, rows } = self.m.patterns[pattern];
        let slots = (first + usize::from(self.row)) * self.m.channels;
        let mut looping = false;
        for c in 0..self.channels.len() {
            let s = self.m.slots.get(slots + c).copied().unwrap_or_default();
            self.channels[c].current = s;
            if s.effect != fx::DELAY {
                self.play_slot(c)
            }
            let ch = &mut self.channels[c];
            looping |= ch.loop_count > 0;
            if std::mem::take(&mut ch.reset_arpeggio) {
                ch.pitch(0, Slide::Wrap);
                ch.arpeggio = 0
            }
            let vibrating =
                matches!(s.effect, fx::VIBRATO | fx::FINE_VIBRATO | fx::VIBRATO_VOLUME | fx::S3M_VIBRATO_VOLUME) || s.volume >> 4 == 0xB;
            if ch.reset_vibrato && !vibrating {
                ch.vibrato_offset = 0
            }
        }
        if !looping && let Some(n) = self.row_loops.get_mut(self.order * MAX_ROWS + usize::from(self.row)) {
            self.loops = *n;
            *n = n.wrapping_add(1)
        }
        self.row = self.row.wrapping_add(1);
        if self.jump.is_none() && !self.breaking && (u16::from(self.row) >= rows || self.row == 0) {
            self.row = std::mem::take(&mut self.jump_row);
            self.next_order()
        }
    }

    // ---------------------------------------------------------------- ticks

    fn envelopes(&mut self, c: usize) {
        let ch = &mut self.channels[c];
        let Some(ins) = ch.instrument.map(|i| &self.m.instruments[i]) else { return };
        let step = ch.autovibrato_ticks.wrapping_mul(ins.vibrato_rate.into()) as u8;
        let wave = i32::from(waveform(ins.vibrato_type, step, &mut self.random));
        ch.autovibrato_offset = (wave * -i32::from(ins.vibrato_depth) / 128) as i8;
        if ch.autovibrato_ticks < ins.vibrato_sweep.into() {
            ch.autovibrato_offset =
                (i32::from(ch.autovibrato_offset) * i32::from(ch.autovibrato_ticks) / i32::from(ins.vibrato_sweep)) as i8
        }
        ch.autovibrato_ticks = ch.autovibrato_ticks.wrapping_add(1);
        ch.fadeout = if ch.sustained { i16::MAX as u16 } else { ch.fadeout.saturating_sub(ins.fadeout) };
        ch.envelope_volume = if ins.volume.count > 0 { ins.volume.next(ch.sustained, &mut ch.volume_frame) } else { MAX_ENVELOPE };
        ch.envelope_panning = if ins.panning.count > 0 { ins.panning.next(ch.sustained, &mut ch.panning_frame) } else { MAX_ENVELOPE / 2 }
    }

    /// Effets continus : à chaque tick, sauf le premier de la ligne.
    fn tick_effects(&mut self, c: usize) {
        let ch = &mut self.channels[c];
        let (amiga, random) = (self.m.amiga, &mut self.random);
        let s = ch.current;
        match s.volume >> 4 {
            6 => ch.slide_volume(s.volume & 0xF),
            7 => ch.slide_volume(s.volume << 4),
            0xB => {
                remember(&mut ch.vibrato, s.volume & 0xF);
                ch.reset_vibrato = false;
                ch.do_vibrato(random)
            }
            0xD => slide(&mut ch.panning, s.volume & 0xF, 255),
            0xE => slide(&mut ch.panning, s.volume << 4, 255),
            0xF => ch.slide_to_target(amiga),
            _ => {}
        }
        let shared = ch.shared;
        match s.effect {
            fx::ARPEGGIO if s.param != 0 => self.arpeggio(c, s.param),
            fx::S3M_ARPEGGIO => self.arpeggio(c, shared),
            fx::PORTA_UP => {
                if s.param > 0 {
                    ch.porta_up = s.param
                }
                ch.pitch(-4 * i32::from(ch.porta_up), Slide::Clamp)
            }
            fx::PORTA_DOWN => {
                if s.param > 0 {
                    ch.porta_down = s.param
                }
                ch.pitch(4 * i32::from(ch.porta_down), Slide::Wrap)
            }
            fx::S3M_PORTA_UP if shared < 0xE0 => ch.pitch(-4 * i32::from(shared), Slide::Cut),
            fx::S3M_PORTA_DOWN if shared < 0xE0 => ch.pitch(4 * i32::from(shared), Slide::Cut),
            fx::TONE_PORTA => ch.slide_to_target(amiga),
            fx::VIBRATO | fx::FINE_VIBRATO => {
                remember(&mut ch.vibrato, s.param);
                ch.reset_vibrato = true;
                ch.do_vibrato(random)
            }
            fx::TONE_PORTA_VOLUME | fx::VIBRATO_VOLUME | fx::VOLUME_SLIDE => {
                if s.effect == fx::TONE_PORTA_VOLUME {
                    ch.slide_to_target(amiga)
                } else if s.effect == fx::VIBRATO_VOLUME {
                    ch.reset_vibrato = true;
                    ch.do_vibrato(random)
                }
                if s.param > 0 {
                    ch.volume_slide = s.param
                }
                ch.slide_volume(ch.volume_slide)
            }
            fx::S3M_VOLUME_SLIDE | fx::S3M_VIBRATO_VOLUME | fx::S3M_TONE_PORTA_VOLUME => {
                let (x, y) = (shared >> 4, shared & 0xF);
                if x == 0 || y == 0 || x != 0xF && y != 0xF {
                    if s.effect == fx::S3M_VIBRATO_VOLUME {
                        ch.reset_vibrato = true;
                        ch.do_vibrato(random)
                    } else if s.effect == fx::S3M_TONE_PORTA_VOLUME {
                        ch.slide_to_target(amiga)
                    }
                    ch.slide_volume_s3m()
                }
            }
            fx::TREMOLO => {
                remember(&mut ch.tremolo, s.param);
                ch.do_tremolo(ch.tremolo, random)
            }
            fx::S3M_TREMOLO => {
                ch.do_tremolo(shared, random);
                ch.volume_offset >>= 1
            }
            fx::GLOBAL_VOLUME_SLIDE => {
                if s.param > 0 {
                    ch.global_volume_slide = s.param
                }
                slide(&mut self.global_volume, ch.global_volume_slide, MAX_VOLUME)
            }
            fx::KEY_OFF if self.tick == s.param => self.key_off(c),
            fx::PANNING_SLIDE => {
                if s.param > 0 {
                    ch.panning_slide = s.param
                }
                slide(&mut ch.panning, ch.panning_slide, 255)
            }
            fx::MULTI_RETRIG => {
                let p = ch.retrig;
                self.multi_retrig(c, p)
            }
            fx::S3M_MULTI_RETRIG => self.multi_retrig(c, shared),
            fx::TREMOR => {
                if s.param > 0 {
                    ch.tremor = s.param
                }
                ch.do_tremor(ch.tremor)
            }
            fx::S3M_TREMOR => ch.do_tremor(shared),
            fx::RETRIGGER if s.param > 0 && self.tick.is_multiple_of(s.param) => {
                ch.restart_instrument();
                self.trigger_note(c);
                self.envelopes(c)
            }
            fx::CUT if self.tick == s.param => ch.volume = 0,
            fx::DELAY if self.tick == s.param => {
                self.play_slot(c);
                self.channels[c].restart_instrument();
                if !is_off(s.note) {
                    self.trigger_note(c)
                }
                self.envelopes(c)
            }
            _ => {}
        }
    }

    fn next_tick(&mut self) {
        if self.tick >= self.tempo {
            self.tick = 0;
            self.extra_done = self.extra_done.wrapping_add(1)
        }
        if self.tick == 0 && (self.extra_rows == 0 || self.extra_done > self.extra_rows) {
            (self.extra_rows, self.extra_done) = (0, 0);
            self.next_row()
        }
        for c in 0..self.channels.len() {
            self.envelopes(c);
            if self.tick != 0 || self.extra_done != 0 {
                self.tick_effects(c)
            }
            if self.channels[c].period == 0 {
                continue;
            }
            let step = (u64::from(self.frequency(&self.channels[c])) * u64::from(STEPS) + u64::from(self.rate / 2)) / u64::from(self.rate);
            let ch = &mut self.channels[c];
            ch.step = step as u32;
            let mut v = (i32::from(ch.volume) - i32::from(ch.volume_offset)).clamp(0, MAX_VOLUME.into());
            v = v * i32::from(ch.envelope_volume) * i32::from(ch.fadeout) / 4 * i32::from(self.global_volume);
            let v = v as f32 / i32::MAX as f32;
            let mut pan = ch.panning;
            for (by, half) in [(i32::from(ch.base_panning) - 128, 128), (i32::from(ch.envelope_panning) - 32, 32)] {
                pan = pan.wrapping_add((by * (128 - (i32::from(pan) - 128).abs()) / half) as u8)
            }
            ch.targets = [v * ((256 - i32::from(pan)) as f32 / 256.0).sqrt(), v * (f32::from(pan) / 256.0).sqrt()]
        }
        self.tick = self.tick.wrapping_add(1);
        self.remaining = self.remaining.wrapping_add(self.rate * (10 * TICK / 4) / u32::from(self.bpm.max(1)))
    }
}
