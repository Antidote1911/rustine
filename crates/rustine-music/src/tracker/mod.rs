//! Lecteur de modules, porté de libxm (Romain « Artefact2 » Dalmaso, WTFPL) : mêmes échantillons en sortie.
//! Un fichier abîmé ne provoque jamais d'erreur : ce qui manque vaut zéro, ce qui dépasse est ignoré.

mod load;
mod play;

pub use play::Player;

const MAX_NOTE: usize = 96;
const MAX_VOLUME: u8 = 64;
const MAX_ENVELOPE: u8 = 64;
const MAX_ROWS: usize = 256;
const ORDERS: usize = 256;

const KEY_OFF: u8 = 128;
/// Rejoue la dernière note du canal.
const RETRIGGER: u8 = 97;
/// Change d'échantillon sans rejouer la note (« ghost instrument » de ProTracker).
const SWITCH: u8 = 98;

const SINE: u8 = 0;
const RAMP_DOWN: u8 = 1;
const SQUARE: u8 = 2;
const RANDOM: u8 = 3;
const RAMP_UP: u8 = 4;

/// Effets une fois le module chargé : les numéros ne sont pas tous ceux du format XM.
#[rustfmt::skip]
mod fx {
    pub const ARPEGGIO: u8 = 0;
    pub const PORTA_UP: u8 = 1;
    pub const PORTA_DOWN: u8 = 2;
    pub const TONE_PORTA: u8 = 3;
    pub const VIBRATO: u8 = 4;
    pub const TONE_PORTA_VOLUME: u8 = 5;
    pub const VIBRATO_VOLUME: u8 = 6;
    pub const TREMOLO: u8 = 7;
    pub const PANNING: u8 = 8;
    pub const SAMPLE_OFFSET: u8 = 9;
    pub const VOLUME_SLIDE: u8 = 0x0A;
    pub const JUMP: u8 = 0x0B;
    pub const VOLUME: u8 = 0x0C;
    pub const BREAK: u8 = 0x0D;
    pub const TEMPO: u8 = 0x0E;
    pub const BPM: u8 = 0x0F;
    pub const GLOBAL_VOLUME: u8 = 0x10;
    pub const GLOBAL_VOLUME_SLIDE: u8 = 0x11;
    pub const EXTRA_FINE_PORTA_UP: u8 = 0x12;
    pub const EXTRA_FINE_PORTA_DOWN: u8 = 0x13;
    pub const KEY_OFF: u8 = 0x14;
    pub const ENVELOPE_POSITION: u8 = 0x15;
    pub const FINE_VIBRATO: u8 = 0x16;
    pub const S3M_PORTA_UP: u8 = 0x17;
    pub const S3M_PORTA_DOWN: u8 = 0x18;
    pub const PANNING_SLIDE: u8 = 0x19;
    pub const S3M_VIBRATO_VOLUME: u8 = 0x1A;
    pub const MULTI_RETRIG: u8 = 0x1B;
    pub const S3M_TONE_PORTA_VOLUME: u8 = 0x1C;
    pub const TREMOR: u8 = 0x1D;
    pub const ROW_LOOP: u8 = 0x1E;
    pub const S3M_VOLUME_SLIDE: u8 = 0x1F;
    pub const S3M_MULTI_RETRIG: u8 = 0x20;
    pub const FINE_PORTA_UP: u8 = 0x21;
    pub const FINE_PORTA_DOWN: u8 = 0x22;
    pub const GLISSANDO: u8 = 0x23;
    pub const VIBRATO_CONTROL: u8 = 0x24;
    pub const FINETUNE: u8 = 0x25;
    pub const PATTERN_LOOP: u8 = 0x26;
    pub const TREMOLO_CONTROL: u8 = 0x27;
    pub const CHANNEL_PANNING: u8 = 0x28;
    pub const RETRIGGER: u8 = 0x29;
    pub const FINE_VOLUME_UP: u8 = 0x2A;
    pub const FINE_VOLUME_DOWN: u8 = 0x2B;
    pub const CUT: u8 = 0x2C;
    pub const DELAY: u8 = 0x2D;
    pub const DELAY_PATTERN: u8 = 0x2E;
    pub const S3M_TREMOLO: u8 = 0x2F;
    pub const S3M_ARPEGGIO: u8 = 0x30;
    pub const S3M_TREMOR: u8 = 0x31;
    pub const MOD_SAMPLE_OFFSET: u8 = 0x33;
    /// Ne fait rien, mais son paramètre reste en mémoire (S3M).
    pub const NOP: u8 = 0xFF;
}

#[derive(Clone, Copy, Default)]
struct Slot {
    note: u8,
    instrument: u8,
    volume: u8,
    effect: u8,
    param: u8,
}

struct Pattern {
    /// Numéro de sa première ligne dans le module.
    first: usize,
    rows: u16,
}

#[derive(Clone, Copy, Default)]
struct Envelope {
    points: [(u16, u8); 12],
    /// 0 : pas d'enveloppe ; sinon au moins 2.
    count: u8,
    /// 128 : aucun.
    sustain: u8,
    loop_start: u8,
    loop_end: u8,
}

struct Instrument {
    volume: Envelope,
    panning: Envelope,
    /// Échantillon de chaque note ; u16::MAX : aucun.
    samples: [u16; MAX_NOTE],
    fadeout: u16,
    vibrato_type: u8,
    vibrato_sweep: u8,
    vibrato_depth: u8,
    vibrato_rate: u8,
}
impl Instrument {
    fn new(sample: u16) -> Self {
        Self {
            volume: Envelope::default(),
            panning: Envelope::default(),
            samples: [sample; MAX_NOTE],
            fadeout: 0,
            vibrato_type: 0,
            vibrato_sweep: 0,
            vibrato_depth: 0,
            vibrato_rate: 0,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Sample {
    start: usize,
    /// Aussi la fin de la boucle.
    length: u32,
    /// 0 : pas de boucle.
    loop_length: u32,
    ping_pong: bool,
    volume: u8,
    panning: u8,
    finetune: i8,
    relative_note: i8,
}

struct Module {
    name: String,
    channels: usize,
    orders: [u8; ORDERS],
    length: usize,
    restart: u8,
    patterns: Vec<Pattern>,
    slots: Vec<Slot>,
    instruments: Vec<Instrument>,
    samples: Vec<Sample>,
    data: Vec<f32>,
    tempo: u8,
    bpm: u8,
    global_volume: u8,
    channel_panning: [u8; 256],
    amiga: bool,
    fast_slides: bool,
}
impl Module {
    fn new(channels: usize) -> Self {
        Self {
            name: String::new(),
            channels,
            orders: [0; ORDERS],
            length: 0,
            restart: 0,
            patterns: vec![],
            slots: vec![],
            instruments: vec![],
            samples: vec![],
            data: vec![],
            tempo: 6,
            bpm: 125,
            global_volume: MAX_VOLUME,
            channel_panning: [128; 256],
            amiga: true,
            fast_slides: false,
        }
    }
}
