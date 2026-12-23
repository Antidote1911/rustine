//! État affiché par la fenêtre du patch, et son dessin.

use crate::canvas::*;
use crate::demo::draw_demo;
use crate::labels::{Labels, labels, system_language};
use rustine_core::host::Level;
use rustine_core::messages::translated;
use rustine_core::model::PatchInfo;
use rustine_core::skin::*;
use std::rc::Rc;

const RED: u32 = 0xFF5D6C;
const GREEN: u32 = 0x4DF08A;
/// Largeur des noms, à gauche des valeurs.
pub(crate) const LABELS: i32 = 116;
/// Échantillons de l'oscilloscope.
pub const SCOPE: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Id {
    Close,
    Minimize,
    Music,
    Patch,
    Restore,
    About,
    Exit,
    Url,
    ShowInfo,
    ShowLog,
    CopyLog,
    SaveLog,
    Ok,
    Cancel,
}
impl Id {
    /// Numéro du bouton du bas dans l'apparence.
    fn action(self) -> Option<usize> {
        [Id::Patch, Id::Restore, Id::About, Id::Exit].iter().position(|&i| i == self)
    }
}

struct Button {
    r: Rect,
    id: Id,
    enabled: bool,
}

/// Question posée dans la fenêtre.
#[derive(Clone, Debug, PartialEq)]
pub enum Prompt {
    Overwrite(String),
    /// Question et saisie en cours.
    Input(String, String),
}

/// Lignes du bloc titre : application (ou titre seul) en grand, titre dessous.
pub(crate) struct TitlePlace {
    pub scale: i32,
    pub y: i32,
    pub caption: i32,
    /// Largeur utile.
    pub room: i32,
}
pub(crate) fn title_place(b: &Block, title: &str, window_width: i32) -> TitlePlace {
    // En haut à droite, laisse la place des boutons de la fenêtre.
    let room = b.w - if b.y < TOP_MARGIN && b.x + b.w > window_width - 60 { 132 } else { 32 };
    let scale = (2..=4).rfind(|s| length(title) * CHAR * s <= room && 16 * s + 26 <= b.h).unwrap_or(1);
    let y = b.y + (b.h - 16 * scale - 22) / 2;
    TitlePlace { scale, y, caption: y + 16 * scale + 6, room }
}
pub(crate) fn info_box(b: &Block) -> Rect {
    rect(b.x, b.y + 18, b.w, b.h - 18)
}

/// Barre de progression dans le cadre du journal, avec sa ligne de texte si la place le permet.
#[derive(Clone, Copy)]
struct BarPlace {
    bar: Rect,
    label: Option<Rect>,
    /// Lignes du journal qui restent, et la première.
    rows: i32,
    top: i32,
}
fn place_bar(s: &Skin, area: Rect, pad_x: i32, pad_y: i32) -> Option<BarPlace> {
    let look = &s.progress;
    let (height, width) = (look.height as i32, area.w - 2 * pad_x - 8);
    if look.hidden || width < 40 {
        return None;
    }
    [look.text != ProgressText::None, false].into_iter().find_map(|text| {
        let line = if text { LINE + 3 } else { 0 };
        let need = line + height + 6; // 6 : écart avec le journal
        let rows = (area.h - 2 * pad_y - need) / LINE;
        let y = if look.top { area.y + pad_y } else { area.y + area.h - pad_y - need + 6 };
        (rows >= 1).then(|| BarPlace {
            bar: rect(area.x + pad_x, y + line, width, height),
            label: text.then(|| rect(area.x + pad_x, y, width, LINE)),
            rows,
            top: if look.top { area.y + pad_y + need } else { area.y + pad_y },
        })
    })
}

/// Boutons du bas : en ligne, ou en colonne si le bloc est assez haut.
pub(crate) fn button_place(s: &Skin, i: i32) -> Rect {
    const N: i32 = 4;
    let b = &s.buttons;
    let vertical = buttons_in_column(b);
    let room = if vertical { b.h - N * 20 } else { b.w - N * 64 };
    let gap = if s.modern { (s.button_gap as i32).clamp(0, (room / (N - 1)).max(0)) } else { 8 };
    let extent = ((if vertical { b.h } else { b.w }) - gap * (N - 1)) / N;
    let at = i * (extent + gap);
    let cell = if vertical { rect(b.x, b.y + at, b.w, extent) } else { rect(b.x + at, b.y, extent, b.h) };
    if !s.modern {
        return cell;
    }
    let look = s.action(i as usize);
    let sized = |wanted: u32, least: i32, cell: i32| if wanted > 0 { cell.min(least.max(wanted as i32)) } else { cell };
    let (w, h) = (sized(look.width, 64, cell.w), sized(look.height, 20, cell.h));
    rect(cell.x + (cell.w - w) / 2, cell.y + (cell.h - h) / 2, w, h)
}

pub struct LogLine {
    pub level: Level,
    pub text: String,
}

/// Exécution fictive de l'aperçu.
#[derive(Default)]
pub(crate) struct Sample {
    pub disabled: bool,
    pub restored: bool,
    pub start: f64,
    pub fixed: Option<f64>,
}

pub struct View {
    info: Rc<PatchInfo>,
    skin: Rc<Skin>, // sans ses images, déjà préparées
    w: i32,
    h: i32,
    area: Rect, // cadre des informations et du journal
    pad_x: i32,
    pad_y: i32,
    text_chars: i32,
    max_rows: i32,
    bar: Option<BarPlace>,
    dots: Vec<(f32, f32, f32)>,        // position et vitesse, de 0 à 1
    back: Rc<Vec<u32>>,                // image de fond, à la taille de la fenêtre
    pictures: Vec<Option<Rc<Pixels>>>, // par calque
    c: Canvas,
    buttons: Vec<Button>,

    /// Secondes depuis l'ouverture.
    pub time: f64,
    pub labels: &'static Labels,
    pub mouse: (i32, i32),
    pub pressed: Option<Id>,
    pub show_log: bool,
    pub about: bool,
    pub confirm_restore: bool,
    pub prompt: Option<Prompt>,
    /// Le journal vient d'être copié.
    pub copied_at: f64,
    pub scroll: i32,
    pub simulate: bool,
    pub running: bool,
    /// Résultat de la dernière exécution.
    pub ok: bool,
    /// Patché : le bouton est grisé.
    pub done: bool,
    /// `None` : pas de musique.
    pub music: Option<bool>,
    /// Onde à dessiner, `SCOPE` échantillons.
    pub scope: Vec<f32>,
    pub progress: f64,
    pub operation: String,
    shown_progress: f64,
    tracked: bool, // une exécution a commencé
    info_lines: Vec<String>,
    state_lines: usize, // au début de info_lines
    applied: bool,
    log: Vec<LogLine>,
    pub(crate) sample: Option<Sample>,
}

impl View {
    pub fn new(info: &PatchInfo) -> Self {
        let mut skin = info.skin.clone();
        skin.normalize();
        let (w, h) = (skin.width as i32, skin.height as i32);
        let area = info_box(&skin.info);
        let pad_x = if skin.modern { skin.padding as i32 } else { 8 };
        let pad_y = (pad_x - 2).min((area.h - LINE) / 2);
        let text_chars = (area.w - 2 * pad_x - 12) / CHAR;
        let mut seed = 12345u32;
        let mut random = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / 16777216.0
        };
        let dots = (0..(90 * w * h / (560 * 492)).clamp(60, 400)).map(|_| (random(), random(), random() * random())).collect();
        let mut c = Canvas::new(w, h);
        let mut back = vec![];
        if let Some(image) = unpack_image(&skin.background) {
            // couvre toute la fenêtre, sans déformer
            let k = (f64::from(w) / f64::from(image.w)).max(f64::from(h) / f64::from(image.h));
            let all = scaled(&image, w.max((f64::from(image.w) * k).ceil() as i32), h.max((f64::from(image.h) * k).ceil() as i32));
            for y in 0..h {
                let under = mix(skin.top, skin.bottom, y as f32 / h as f32);
                let row = &all.px[((y + (all.h - h) / 2) * all.w + (all.w - w) / 2) as usize..][..w as usize];
                back.extend(row.iter().map(|p| mix(under, p & 0xFFFFFF, (p >> 24) as f32 / 255.0 * skin.light as f32 / 100.0)))
            }
        }
        gradient(&skin, w, h, &mut back);
        let mut pictures = vec![None; skin.layer_count()];
        if let Some(image) = unpack_image(&skin.logo_image).filter(|_| !skin.logo.hidden) {
            let k = (f64::from(skin.logo.w) / f64::from(image.w)).min(f64::from(skin.logo.h) / f64::from(image.h));
            let size = |n: i32| ((f64::from(n) * k) as i32).max(1);
            pictures[LOGO] = Some(Rc::new(scaled(&image, size(image.w), size(image.h))));
        }
        for l in (0..skin.layer_count()).filter(|&l| is_copy(l)) {
            let b = skin.area(l);
            if !b.hidden
                && let Some(image) = unpack_image(skin.pixels(l))
            {
                pictures[l] = Some(Rc::new(scaled(&image, b.w, b.h)))
            }
            skin.pixels_mut(l).clear();
        }
        c.imported = Some(std::mem::take(&mut skin.glyphs)).filter(|g| g.len() == smooth_characters().len() * 256);
        skin.background.clear();
        skin.logo_image.clear();
        let info = PatchInfo { skin: Skin::default(), music: vec![], icon: vec![], ..info.clone() };
        Self {
            info_lines: wrap(&info.release_info, text_chars),
            info: Rc::new(info),
            w,
            h,
            area,
            pad_x,
            pad_y,
            text_chars,
            max_rows: (area.h - 2 * pad_y) / LINE,
            bar: place_bar(&skin, area, pad_x, pad_y),
            skin: Rc::new(skin),
            dots,
            back: Rc::new(back),
            pictures,
            c,
            buttons: vec![],
            time: 0.0,
            labels: labels(system_language()),
            mouse: (-1, -1),
            pressed: None,
            show_log: false,
            about: false,
            confirm_restore: false,
            prompt: None,
            copied_at: -10.0,
            scroll: 0,
            simulate: false,
            running: false,
            ok: false,
            done: false,
            music: None,
            scope: vec![],
            progress: 0.0,
            operation: String::new(),
            shown_progress: 0.0,
            tracked: false,
            state_lines: 0,
            applied: false,
            log: vec![],
            sample: None,
        }
    }

    pub fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }
    pub fn pixels(&self) -> &[u32] {
        &self.c.px
    }
    /// Bas de la zone qui sert de barre de titre : tout ce qui est au-dessus du premier bloc cliquable.
    pub fn drag_height(&self) -> i32 {
        [&self.skin.fields, &self.skin.info, &self.skin.buttons].iter().filter(|b| !b.hidden).map(|b| b.y).min().unwrap_or(120).min(120)
    }

    // ---------------------------------------------------------------- journal et état

    fn bar_visible(&self) -> Option<BarPlace> {
        self.bar.filter(|_| self.show_log && self.tracked)
    }
    fn rows(&self) -> i32 {
        self.bar_visible().map_or(self.max_rows, |b| b.rows)
    }
    fn line_count(&self) -> i32 {
        if self.show_log { self.log.len() as i32 } else { self.info_lines.len() as i32 }
    }
    pub fn max_scroll(&self) -> i32 {
        (self.line_count() - self.rows()).max(0)
    }
    pub fn scroll_by(&mut self, lines: i32) {
        self.scroll = (self.scroll + lines).clamp(0, self.max_scroll())
    }
    pub fn show_tab(&mut self, log: bool) {
        self.show_log = log;
        self.scroll = if log { self.max_scroll() } else { 0 }
    }
    pub fn overlay(&self) -> bool {
        self.about || self.confirm_restore || self.prompt.is_some()
    }
    /// Une exécution commence.
    pub fn begin(&mut self) {
        self.log.clear();
        self.show_log = true;
        self.tracked = true;
        self.scroll = 0;
        (self.progress, self.shown_progress) = (0.0, 0.0);
        self.operation.clear()
    }
    pub fn push_log(&mut self, level: Level, text: &str) {
        let title = level == Level::Info && text.starts_with('[');
        let (room, indent) = if title { (0, "") } else { (2, "  ") };
        self.log.extend(wrap(text, self.text_chars - room).into_iter().map(|l| LogLine { level, text: format!("{indent}{l}") }));
        if self.show_log {
            self.scroll = self.max_scroll()
        }
    }
    /// État du patch, au-dessus des informations ; vide : rien à annoncer.
    pub fn set_state(&mut self, text: &str, applied: bool) {
        self.applied = applied;
        self.info_lines = if text.is_empty() { vec![] } else { wrap(text, self.text_chars) };
        self.state_lines = self.info_lines.len();
        if self.state_lines > 0 {
            self.info_lines.push(String::new())
        }
        self.info_lines.extend(wrap(&self.info.release_info, self.text_chars));
        if !self.show_log {
            self.scroll = self.scroll.min(self.max_scroll())
        }
    }
    /// La barre glisse vers sa valeur ; elle recule d'un coup (boucle, nouvelle exécution).
    pub fn advance(&mut self) {
        let (to, from) = (self.progress, self.shown_progress);
        self.shown_progress = if to < from { to } else { from + (to - from) * 0.25 }
    }
    pub(crate) fn show_sample(&mut self, restored: bool) {
        let [title, patched, back] = self.labels.sample;
        self.log = vec![LogLine { level: Level::Info, text: title.into() }];
        let lines = wrap(if restored { back } else { patched }, self.text_chars);
        self.log.extend(lines.into_iter().map(|text| LogLine { level: Level::Good, text }));
        (self.show_log, self.tracked, self.scroll) = (true, true, 0);
        if let Some(s) = &mut self.sample {
            s.restored = restored
        }
    }
    pub(crate) fn has_log(&self) -> bool {
        !self.log.is_empty()
    }

    // ---------------------------------------------------------------- souris

    /// Bouton actif sous la souris.
    pub fn hovered(&self) -> Option<Id> {
        self.buttons.iter().find(|b| b.enabled && self.over(b.r)).map(|b| b.id)
    }
    fn over(&self, r: Rect) -> bool {
        r.has(self.mouse.0, self.mouse.1)
    }
    pub fn press(&mut self) {
        self.pressed = self.hovered()
    }
    /// Le bouton cliqué, si la souris n'en est pas sortie.
    pub fn release(&mut self) -> Option<Id> {
        self.pressed.take().filter(|&id| self.hovered() == Some(id))
    }

    // ---------------------------------------------------------------- dessin

    /// Distance au bord arrondi, en pixels. Le dégradé extérieur est décalé vers le bas.
    fn panel(&mut self, r: Rect, color: u32, fill: f32, border: f32, shadow: f32) {
        if !self.skin.modern {
            return self.c.frame(r, color, fill, border);
        }
        let radius = (self.skin.radius as i32).min(r.w / 2).min(r.h / 2);
        let strength = shadow * self.skin.shadow as f32 / 100.0;
        let fringe = if strength > 0.0 { 6 } else { 0 };
        for j in -fringe..r.h + fringe {
            let dy = j.min(r.h - 1 - j);
            let spread = 3.0 + 3.0 * ((j as f32 + 0.5) / r.h as f32).clamp(0.0, 1.0);
            for i in -fringe..r.w + fringe {
                let dx = i.min(r.w - 1 - i);
                let (x, y) = (r.x + i, r.y + j);
                if dx >= 1 && dy >= 1 && (dx >= radius || dy >= radius) {
                    if fill > 0.0 {
                        self.c.blend(x, y, color, fill)
                    }
                    continue;
                }
                let distance = if dx < radius && dy < radius {
                    let (u, v) = ((radius - dx) as f32 - 0.5, (radius - dy) as f32 - 0.5);
                    (u * u + v * v).sqrt() - radius as f32
                } else {
                    -(dx.min(dy) as f32) - 0.5
                };
                let cover = (0.5 - distance).clamp(0.0, 1.0);
                if strength > 0.0 && cover < 1.0 {
                    let fade = (1.0 - distance / spread).clamp(0.0, 1.0);
                    self.c.blend(x, y, 0, strength * fade * fade * (1.0 - cover))
                }
                if cover > 0.0 {
                    let edge = (1.5 + distance).clamp(0.0, 1.0);
                    self.c.blend(x, y, color, cover * (fill + edge * (border.max(fill) - fill)))
                }
            }
        }
    }

    fn button(&mut self, r: Rect, label: &str, id: Id, mut enabled: bool, main: bool) {
        let s = self.skin.clone();
        let action = id.action();
        enabled &= action.is_none() || !self.sample.as_ref().is_some_and(|s| s.disabled);
        let (mut accent, mut solid, mut explicit) = (s.accent, false, false);
        let mut label = label.to_string();
        let room = (r.w - 6) / CHAR;
        if length(&label) > room {
            match id {
                Id::Restore => label = self.labels.restore_short.into(),
                Id::About => label = "Info".into(),
                Id::Patch if !self.simulate => label = "Patch".into(),
                _ => {}
            }
        }
        let (hovered, held) = (self.over(r), self.pressed == Some(id));
        if let Some(i) = action.filter(|_| s.modern) {
            let look = s.action(i);
            if look.color < AUTO {
                accent = look.color
            }
            if !look.label.is_empty() && !(id == Id::Patch && self.simulate) {
                label = look.label.clone() // « Simuler » doit rester visible
            }
            if !look.icon.is_empty() && length(&label) + 2 <= room {
                label = format!("{} {label}", look.icon)
            }
            solid = look.solid;
            let states = s.states(i);
            let custom = match (enabled, hovered, held) {
                (false, ..) => states.disabled,
                (_, false, _) => AUTO,
                (_, _, true) => states.pressed,
                _ => states.hover,
            };
            explicit = custom < AUTO;
            if explicit {
                accent = custom
            }
        }
        let label = elide(&label, room);
        self.buttons.push(Button { r, id, enabled });
        let hot = enabled && hovered;
        let down = hot && held;
        let (cx, cy) = (r.x + r.w / 2, r.y + (r.h - LINE) / 2 + i32::from(down));
        if s.modern && solid && (enabled || explicit) {
            let ink = if light_color(accent) { 0x101622 } else { 0xFFFFFF };
            let lift = if down {
                0.18
            } else if hot {
                0.09
            } else {
                0.0
            };
            self.panel(r, if explicit { accent } else { mix(accent, ink, lift) }, 1.0, 1.0, if down { 0.0 } else { 0.8 });
            return self.c.centered(cx, cy, &label, ink, 1, None);
        }
        if self.c.outline.is_some() {
            self.panel(r, s.panel, 0.7, 0.7, 0.0)
        }
        if explicit {
            self.panel(r, accent, 0.15, 1.0, 0.0);
            return self.c.centered(cx, cy, &label, accent, 1, None);
        }
        let (fill, border) = match (enabled, down, hot, main) {
            (false, ..) => (0.03, 0.18),
            (_, true, ..) => (0.5, 0.95),
            (_, _, true, _) => (0.32, 0.95),
            (_, _, _, true) => (0.2, 0.95),
            _ => (0.1, 0.55),
        };
        self.panel(r, accent, fill, border, if enabled && !down { 0.35 } else { 0.0 });
        let ink = if enabled { mix(accent, s.text, if hot { 0.9 } else { 0.6 }) } else { mix(s.panel, s.label, 0.55) };
        self.c.centered(cx, cy, &label, ink, 1, None)
    }

    fn progress_bar(&mut self, place: BarPlace, good: u32, bad: u32) {
        let s = self.skin.clone();
        let look = &s.progress;
        let (mut fraction, mut finished, mut ok, mut operation) = (self.shown_progress, !self.running, self.ok, self.operation.clone());
        if let Some(p) = &self.sample {
            // exécution fictive de 2,5 s
            fraction = p.fixed.unwrap_or(((self.time - p.start) / 2.5).clamp(0.0, 1.0));
            (finished, ok) = (fraction >= 1.0, true);
            let steps = [("[File Check]", "example.txt"), ("[Search & Replace Patch]", "example.txt"), ("[Attached File]", "readme.txt")];
            let (title, file) = steps[((fraction * 3.0) as usize).min(2)];
            let title = translated(self.labels.language, title);
            operation = format!("{}: {file}", title.trim_matches(['[', ']']))
        }
        let fraction = fraction.clamp(0.0, 1.0);
        if finished {
            operation = (if ok { self.labels.done } else { self.labels.failed }).into()
        }
        let result = finished.then_some(if ok { good } else { bad });
        let fill = if finished && !ok {
            bad
        } else if look.fill < AUTO {
            look.fill
        } else {
            s.accent
        };
        let track = if look.track < AUTO { look.track } else { mix(s.panel, s.text, 0.14) };
        if let Some(r) = place.label {
            let amount = format!("{}%", (fraction * 100.0 + 0.5) as i32);
            let percent = matches!(look.text, ProgressText::Percent | ProgressText::Both);
            if percent {
                let color = result.unwrap_or(mix(fill, s.text, 0.35));
                self.c.text(r.x + r.w - length(&amount) * CHAR, r.y, &amount, color, 1, None);
            }
            if look.text != ProgressText::Percent {
                let room = (r.w - if percent { (length(&amount) + 2) * CHAR } else { 0 }) / CHAR;
                let color = result.unwrap_or(mix(s.text, s.label, 0.25));
                self.c.text(r.x, r.y, &elide(&operation, room), color, 1, None);
            }
        }
        let r = place.bar;
        self.panel(r, track, 1.0, 1.0, 0.0);
        if look.style == ProgressStyle::Segments {
            let inset = if r.h >= 10 {
                2
            } else if r.h >= 4 {
                1
            } else {
                0
            };
            let (size, gap) = (r.h.max(4), 2);
            let count = ((r.w - 2 * inset + gap) / (size + gap)).max(1);
            let lit = fraction * f64::from(count);
            for k in (0..count).take_while(|&k| f64::from(k) < lit) {
                let a = ((lit - f64::from(k)) as f32).min(1.0);
                let x0 = r.x + inset + k * (size + gap);
                for y in r.y + inset..r.y + r.h - inset {
                    for x in x0..x0 + size {
                        self.c.blend(x, y, fill, a)
                    }
                }
            }
            return;
        }
        let filled = (f64::from(r.w) * fraction + 0.5) as i32;
        if filled <= 0 {
            return;
        }
        self.c.clip = rect(r.x, r.y, filled, r.h);
        self.panel(r, fill, 1.0, 1.0, 0.0);
        if look.style == ProgressStyle::Striped {
            // bandes obliques qui avancent, sur les seuls points pleins
            let ink = if light_color(fill) { 0 } else { 0xFFFFFF };
            let shift = if finished { 0 } else { (self.time * 24.0) as i32 };
            for y in r.y..r.y + r.h {
                for x in r.x..r.x + filled {
                    if (x - r.x + y - r.y - shift).rem_euclid(12) < 6 && self.c.px[(y * self.w + x) as usize] == fill {
                        self.c.blend(x, y, ink, 0.2)
                    }
                }
            }
        }
        self.c.unclip()
    }

    fn background(&mut self) {
        let s = self.skin.clone();
        let (t, w, h) = (self.time as f32, self.w as f32, self.h as f32);
        if self.back.is_empty() {
            for y in 0..self.h {
                let glow = if s.modern { 0.0 } else { (1.0 - y as f32 / 110.0).max(0.0) };
                let color = mix(mix(s.top, s.bottom, y as f32 / h), s.accent, glow * glow * 0.16);
                self.c.fill(rect(0, y, self.w, 1), color)
            }
        } else {
            self.c.px.copy_from_slice(&self.back)
        }
        let c = &mut self.c;
        if s.effect == Effect::Plasma {
            for y in (0..self.h).step_by(4) {
                for x in (0..self.w).step_by(4) {
                    let (u, v) = (x as f32 * 0.018, y as f32 * 0.022);
                    let sum =
                        (u + t * 0.9).sin() + (v - t * 0.7).sin() + ((u + v) * 0.7 + t * 0.5).sin() + ((u * u + v * v).sqrt() - t).sin();
                    let a = (sum + 4.0) / 8.0;
                    for k in 0..16 {
                        c.blend(x + k % 4, y + k / 4, s.accent, a * a * 0.45)
                    }
                }
            }
        }
        let drawn = draw_demo(&mut c.px, self.w, self.h, self.time, &s);
        c.outline = drawn.then(|| if s.modern { s.panel } else { mix(s.panel, 0, 0.5) });
        let wrapped = |v: f32, n: f32| v - (v / n).floor() * n;
        let spot = |c: &mut Canvas, x: f32, y: f32, color: u32, a: f32| {
            // 2 points de large
            let (x, y) = (x as i32, y as i32);
            c.add(x, y, color, a);
            c.add(x + 1, y, color, a * 0.6);
            c.add(x, y + 1, color, a * 0.6)
        };
        for (n, &(dx, dy, ds)) in self.dots.iter().enumerate() {
            let speed = 8.0 + ds * 70.0;
            let light = (speed / 70.0).clamp(0.15, 1.0);
            match s.effect {
                Effect::Stars => {
                    let (x, y) = (wrapped(dx * w - speed * t, w) as i32, (dy * h) as i32);
                    c.add(x, y, 0xC8D4FF, light);
                    if speed > 45.0 {
                        c.add(x + 1, y, 0xC8D4FF, light * 0.4)
                    }
                }
                Effect::Warp => {
                    // étoiles qui viennent vers nous, avec leur traînée
                    let z = wrapped(ds * 7.0 + dx * 3.0 - t * 0.35, 1.0) + 0.04;
                    for k in 0..6 {
                        let q = 0.14 / (z + k as f32 * 0.008);
                        let (x, y) = ((0.5 + (dx - 0.5) * q * 4.0) * w, (0.5 + (dy - 0.5) * q * 4.0) * h);
                        spot(c, x, y, mix(0xC8D4FF, s.accent, 0.4), (1.04 - z) * (1.0 - k as f32 / 6.0) * 0.8)
                    }
                }
                Effect::Snow => {
                    let x = wrapped(dx * w + (t * 0.8 + dy * 40.0).sin() * 14.0, w);
                    spot(c, x, wrapped(dy * h + speed * 0.7 * t, h), 0xFFFFFF, 0.25 + light * 0.6)
                }
                Effect::Embers => {
                    let y = wrapped(dy * h - speed * t, h);
                    let x = wrapped(dx * w + (t * 1.3 + dy * 40.0).sin() * 9.0, w);
                    let color = mix(mix(s.accent, 0xFF3010, 0.45), 0xFFE0A0, dx * 0.7);
                    spot(c, x, y, color, light * (0.25 + 0.75 * y / h) * (0.7 + 0.3 * (t * 7.0 + dx * 50.0).sin()))
                }
                Effect::Rain => {
                    // colonnes de caractères
                    let n = n as i32 + 1;
                    if n > self.w * 34 / 560 {
                        break;
                    }
                    let col = (dx * (w / 10.0)) as i32 * 10;
                    let head = (wrapped(dy * 900.0 + (30.0 + speed) * t, h + 200.0) / 16.0) as i32;
                    for k in 0..11.min(head + 1) {
                        let row = head - k;
                        let x = (row * 7919 + n * 104729).wrapping_add(if k == 0 { (t * 8.0) as i32 } else { 0 }) as u32;
                        let g = glyph(char::from(33 + ((x ^ x >> 5) % 94) as u8));
                        let a = if k == 0 { 0.4 } else { 0.22 * (1.0 - k as f32 / 11.0) };
                        for (i, j) in bits(g) {
                            c.add(col + i, row * 16 + j, s.accent, a)
                        }
                    }
                }
                _ => break,
            }
        }
        let b = &s.title;
        if s.bars && !b.hidden {
            // barres « copper » derrière le titre
            c.clip = b.into();
            for k in 0..3 {
                let cy = b.y + b.h * 34 / 82 + ((t * 1.3 + k as f32 * 2.1).sin() * b.h as f32 * 0.25) as i32;
                for j in -7i32..=7 {
                    for x in b.x..b.x + b.w {
                        c.add(x, cy + j, s.accent, (1.0 - j.abs() as f32 / 8.0) * 0.18)
                    }
                }
            }
            c.unclip()
        }
    }

    fn picture(&mut self, l: Layer) {
        let Some(image) = self.pictures[l].clone() else { return };
        let b = self.skin.area(l);
        let (x0, y0) = (b.x + (b.w - image.w) / 2, b.y + (b.h - image.h) / 2);
        for (y, row) in image.px.chunks_exact(image.w as usize).enumerate() {
            for (x, p) in row.iter().enumerate() {
                self.c.blend(x0 + x as i32, y0 + y as i32, p & 0xFFFFFF, (p >> 24) as f32 / 255.0)
            }
        }
    }

    fn scroller(&mut self) {
        let s = self.skin.clone();
        let (b, c) = (&s.scroller, &mut self.c);
        c.clip = b.into();
        let (t, middle) = (self.time as f32, b.y + b.h / 2);
        if self.scope.len() == SCOPE {
            // oscilloscope
            let mut last = middle;
            for x in 0..b.w {
                let v = self.scope[x as usize * (SCOPE - 1) / b.w as usize];
                let y = middle + ((v * 2.2).clamp(-1.0, 1.0) * b.h as f32 * 0.4) as i32;
                for j in last.min(y)..=last.max(y) {
                    c.add(b.x + x, j, s.accent, 0.3)
                }
                last = y
            }
        }
        let span = length(&self.info.scroll_text) * 16 + b.w;
        let wave = (b.h - 34).min(40) as f32 / 2.0 - 5.0;
        let head_start = if self.sample.is_some() { f64::from(b.w) * 0.8 } else { 0.0 };
        let start = b.w - ((self.time * 90.0 + head_start) % f64::from(span)) as i32;
        // contour, puis lettres
        for outline in c.outline.map(Some).into_iter().chain([None]) {
            for (n, ch) in self.info.scroll_text.chars().enumerate() {
                let x = start + n as i32 * 16;
                if x <= -16 || x >= b.w {
                    continue;
                }
                let g = glyph(if ch == '\n' { ' ' } else { ch });
                for k in 0..16 {
                    let cx = x + k;
                    let dy = ((cx as f32 * 0.022 + t * 3.2).sin() * wave) as i32;
                    let edge = (cx.min(b.w - cx) as f32 / 48.0).min(1.0);
                    if edge <= 0.0 {
                        continue;
                    }
                    for j in (0..32).filter(|j| g[(j / 2) as usize] & (0x80 >> (k / 2)) != 0) {
                        match outline {
                            Some(o) => c.frame(rect(b.x + cx - 1, middle - 17 + j + dy, 4, 4), o, edge, edge),
                            None => c.blend(b.x + cx, middle - 16 + j + dy, mix(s.text, s.accent, j as f32 / 31.0), edge),
                        }
                    }
                }
            }
        }
        c.unclip()
    }

    fn title(&mut self) {
        let (s, info, c) = (self.skin.clone(), self.info.clone(), &mut self.c);
        let (b, accent) = (&s.title, s.accent);
        let caption = if info.caption.is_empty() { "Patch" } else { &info.caption };
        let title = if info.application.is_empty() { caption } else { &info.application };
        let place = title_place(b, title, self.w);
        let (cx, scale) = (b.x + b.w / 2, place.scale);
        let shown = elide(title, place.room / CHAR / scale);
        let below = (!info.application.is_empty()).then(|| elide(caption, (b.w - 48) / CHAR));
        if s.modern {
            c.centered(cx, place.y, &shown, s.text, scale, None);
            if let Some(t) = below {
                c.centered(cx, place.caption, &t, s.label, 1, None)
            }
            return;
        }
        c.centered(cx + 2, place.y + 2, &shown, mix(s.top, 0, 0.6), scale, None);
        c.centered(cx, place.y, &shown, s.text, scale, Some(mix(accent, s.text, 0.15)));
        if let Some(t) = below {
            c.centered(cx, place.caption, &format!("· {t} ·"), mix(accent, s.label, 0.5), 1, None)
        }
        for x in b.x + 16..b.x + b.w - 16 {
            let shine = (x as f32 * 0.012 - self.time as f32 * 1.5).sin().max(0.0).powf(6.0);
            c.blend(x, b.y + b.h - 1, accent, 0.25 + 0.75 * shine)
        }
    }

    fn fields(&mut self, opacity: f32) {
        let (s, info) = (self.skin.clone(), self.info.clone());
        let b = &s.fields;
        for (i, (name, value)) in
            [("URL", &info.url), (self.labels.author, &info.author), (self.labels.date, &info.date)].iter().enumerate()
        {
            let y = b.y + i as i32 * (b.h / 3);
            self.c.text(b.x + 8, y + 2, name, s.label, 1, None);
            self.panel(rect(b.x + LABELS, y, b.w - LABELS, 21), s.panel, opacity * 0.9, opacity * 0.9, opacity * 0.35);
            let shown = elide(value, (b.w - LABELS - 16) / CHAR);
            let r = rect(b.x + LABELS + 8, y + 2, length(&shown) * CHAR, 16);
            let link = i == 0 && value.starts_with("http") && value.len() > 8;
            let color = if link { mix(s.accent, s.text, if self.over(r) { 0.7 } else { 0.15 }) } else { s.text };
            self.c.text(r.x, r.y, &shown, color, 1, None);
            if link {
                self.c.fill(rect(r.x, r.y + 15, r.w, 1), s.accent);
                self.buttons.push(Button { r, id: Id::Url, enabled: true })
            }
        }
    }

    /// Informations ou journal.
    fn information(&mut self, opacity: f32) {
        let s = self.skin.clone();
        let (area, accent, dim) = (self.area, s.accent, s.label);
        let mut left = area.x + 8;
        let mut tabs = vec![(self.labels.info, Id::ShowInfo, !self.show_log)];
        if self.show_log || !self.log.is_empty() {
            tabs.push((self.labels.log, Id::ShowLog, self.show_log))
        }
        for (name, id, on) in tabs {
            let r = rect(left, area.y - 18, length(name) * CHAR, 16);
            let color = if on {
                s.text
            } else if self.over(r) {
                accent
            } else {
                dim
            };
            self.c.text(r.x, r.y, name, color, 1, None);
            if on {
                self.c.fill(rect(r.x, r.y + 16, r.w, 1), accent)
            } else {
                self.buttons.push(Button { r, id, enabled: true })
            }
            left = r.x + r.w + 16
        }
        if self.show_log && !self.running && !self.log.is_empty() {
            // à droite, si la place le permet
            let mut x = area.x + area.w - 8;
            let copy = if self.time - self.copied_at < 2.0 { self.labels.copied } else { self.labels.copy };
            for (name, id) in [(self.labels.save, Id::SaveLog), (copy, Id::CopyLog)] {
                let w = length(name) * CHAR;
                let r = rect(x - w, area.y - 18, w, 16);
                if r.x >= left {
                    self.c.text(r.x, r.y, name, if self.over(r) { s.text } else { accent }, 1, None);
                    self.buttons.push(Button { r, id, enabled: true });
                    x = r.x - 16
                }
            }
        }
        self.panel(area, s.panel, opacity, opacity, opacity * 0.7);
        self.panel(area, accent, 0.0, 0.28, 0.0);
        let (good, bad) = if light_color(s.panel) { (0x087344, 0xB42332) } else { (GREEN, RED) };
        let bar = self.bar_visible();
        let (rows, top, count) = (self.rows(), bar.map_or(area.y + self.pad_y, |b| b.top), self.line_count());
        for i in 0..rows.min(count - self.scroll) {
            let n = (self.scroll + i) as usize;
            let (line, color) = if self.show_log {
                let l = &self.log[n];
                let color = match l.level {
                    Level::Good => good,
                    Level::Bad => bad,
                    _ if l.text.starts_with('[') => accent,
                    _ => mix(s.text, dim, 0.35),
                };
                (&l.text, color)
            } else {
                let color = match n < self.state_lines {
                    true if self.applied => good,
                    true => accent,
                    false => mix(s.text, dim, 0.2),
                };
                (&self.info_lines[n], color)
            };
            self.c.text(area.x + self.pad_x, top + i * LINE, line, color, 1, None);
        }
        if self.max_scroll() > 0 {
            let track = area.h - 8;
            let h = (track * rows / count).max(16);
            let y = area.y + 4 + (track - h) * self.scroll / self.max_scroll();
            self.c.frame(rect(area.x + area.w - 7, y, 3, h), accent, 0.75, 0.0)
        }
        if let Some(b) = bar {
            self.progress_bar(b, good, bad)
        }
    }

    pub fn draw(&mut self) {
        // Sous une boîte de dialogue, seuls ses boutons répondent.
        self.buttons.clear();
        self.c.unclip();
        let s = self.skin.clone();
        self.c.smooth = s.modern;
        self.background();
        let opacity = s.opacity as f32 / 100.0;
        for l in s.order.iter().map(|&l| Layer::from(l)).filter(|&l| !s.area(l).hidden) {
            match l {
                TITLE => self.title(),
                FIELDS => self.fields(opacity),
                INFO => self.information(opacity),
                SCROLLER => self.scroller(),
                BUTTONS => {}
                l => self.picture(l),
            }
        }
        let bar = &s.buttons;
        if !buttons_in_column(bar) && bar.y + bar.h >= self.h - 20 {
            // en bas : sur une bande
            self.c.frame(rect(0, bar.y - 8, self.w, self.h - bar.y + 8), mix(s.top, 0, 0.6), 0.5, 0.0);
            self.c.fill(rect(0, bar.y - 8, self.w, 1), mix(s.bottom, s.accent, 0.3))
        }
        let l = self.labels;
        let (idle, simulate) = (!self.running, self.simulate);
        self.button(button_place(&s, 0), if simulate { l.simulate } else { l.apply }, Id::Patch, idle && !self.done, true);
        self.button(button_place(&s, 1), l.restore, Id::Restore, idle && !simulate, false);
        self.button(button_place(&s, 2), l.about, Id::About, true, false);
        self.button(button_place(&s, 3), l.exit, Id::Exit, idle, false);
        if self.overlay() {
            self.dialog(&s)
        }
        // Les boutons du titre restent actifs partout.
        if self.music.is_some() {
            self.corner(&s, self.w - 72, Id::Music, true)
        }
        self.corner(&s, self.w - 49, Id::Minimize, true);
        self.corner(&s, self.w - 26, Id::Close, idle);
        self.c.frame(rect(0, 0, self.w, self.h), s.accent, 0.0, 0.55)
    }

    fn corner(&mut self, s: &Skin, x: i32, id: Id, enabled: bool) {
        let r = rect(x, 6, 20, 20);
        let (hot, close) = (enabled && self.over(r), id == Id::Close);
        let fill = if !hot {
            0.1
        } else if close {
            0.85
        } else {
            0.35
        };
        let c = &mut self.c;
        c.frame(r, if close && hot { RED } else { s.accent }, fill, 0.45);
        let ink = if hot {
            s.text
        } else if enabled {
            mix(s.label, s.text, 0.4)
        } else {
            mix(s.panel, s.label, 0.5)
        };
        match id {
            Id::Minimize => c.fill(rect(r.x + 5, r.y + 13, 10, 2), ink),
            Id::Close => {
                for i in 0..8 {
                    c.fill(rect(r.x + 6 + i, r.y + 6 + i, 2, 1), ink);
                    c.fill(rect(r.x + 13 - i, r.y + 6 + i, 2, 1), ink)
                }
            }
            _ => {
                let on = self.music == Some(true);
                c.text(r.x + 6, r.y + 2, "♪", if on { mix(s.accent, s.text, 0.4) } else { s.label }, 1, None);
                if !on {
                    c.fill(rect(r.x + 3, r.y + 10, 14, 1), RED)
                }
            }
        }
        self.buttons.push(Button { r, id, enabled })
    }

    fn dialog(&mut self, s: &Skin) {
        self.buttons.clear();
        let shade = mix(s.top, 0, 0.6);
        for y in 1..self.h - 1 {
            for x in 1..self.w - 1 {
                self.c.blend(x, y, shade, 0.6)
            }
        }
        let l = self.labels;
        let prompt = self.prompt.clone().filter(|_| !self.about && !self.confirm_restore);
        let (title, text, typed) = match &prompt {
            _ if self.about => (l.about, self.info.about.clone(), None),
            Some(Prompt::Input(question, typed)) => (l.input, question.clone(), Some(typed)),
            Some(Prompt::Overwrite(path)) => (l.overwrite, format!("{}\n\n{path}", l.overwrite_question), None),
            None => (l.restore, l.restore_question.into(), None),
        };
        let width = (self.w - 20).min(450);
        let mut lines = wrap(&text, (width - 34) / CHAR);
        lines.truncate(((self.h - 130) / LINE).max(1) as usize);
        let h = 40 + lines.len() as i32 * LINE + if typed.is_some() { 30 } else { 0 } + 46;
        let r = rect((self.w - width) / 2, (self.h - h) / 2, width, h);
        self.panel(r, s.panel, 0.96, 0.96, 1.0);
        self.panel(r, s.accent, 0.0, 0.8, 0.0);
        self.c.text(r.x + 14, r.y + 8, title, mix(s.accent, s.text, 0.2), 1, None);
        self.c.frame(rect(r.x + 1, r.y + 28, r.w - 2, 1), s.accent, 0.0, 0.4);
        let mut y = r.y + 38;
        for l in &lines {
            self.c.text(r.x + 15, y, l, s.text, 1, None);
            y += LINE
        }
        if let Some(typed) = typed {
            let f = rect(r.x + 15, y + 6, r.w - 30, 22);
            self.panel(f, shade, 0.8, 0.8, 0.0);
            self.panel(f, s.accent, 0.0, 0.6, 0.0);
            let hidden = (length(typed) - (f.w - 20) / CHAR).max(0) as usize; // la fin reste visible
            let shown: String = typed.chars().skip(hidden).collect();
            let end = self.c.text(f.x + 5, f.y + 3, &shown, s.text, 1, None);
            if self.time % 1.0 < 0.6 {
                self.c.fill(rect(end + 1, f.y + 4, 1, 14), s.text)
            }
        }
        let y = r.y + r.h - 36;
        if self.about {
            return self.button(rect(r.x + r.w / 2 - 45, y, 90, 24), "OK", Id::Ok, true, false);
        }
        let (yes, no) = if typed.is_some() { ("OK", l.cancel) } else { (l.yes, l.no) };
        self.button(rect(r.x + r.w / 2 - 98, y, 90, 24), yes, Id::Ok, true, false);
        self.button(rect(r.x + r.w / 2 + 8, y, 90, 24), no, Id::Cancel, true, false)
    }
}

/// Dégradé réglé dans le studio. Les extrémités suivent les couleurs de l'apparence.
fn gradient(s: &Skin, w: i32, h: i32, back: &mut Vec<u32>) {
    let plain = s.stops.is_empty() && s.angle == 90 && s.start_opacity == 100 && s.end_opacity == 100;
    if !s.gradient_over_image && (plain || !back.is_empty()) {
        return;
    }
    let angle = f64::from(s.angle) * std::f64::consts::PI / 180.0;
    let (dx, dy) = (angle.cos(), angle.sin());
    let span = dx.abs() * f64::from(w - 1) + dy.abs() * f64::from(h - 1);
    let mut stops = vec![GradientStop { position: 0, color: s.top, opacity: s.start_opacity }];
    stops.extend(s.stops.iter().cloned());
    stops.push(GradientStop { position: 100, color: s.bottom, opacity: s.end_opacity });
    if back.is_empty() {
        back.resize((w * h) as usize, s.panel)
    }
    for (n, pixel) in (0..).zip(back.iter_mut()) {
        let (x, y) = (f64::from(n % w) - f64::from(w - 1) * 0.5, f64::from(n / w) - f64::from(h - 1) * 0.5);
        let t = 50.0 + 100.0 * (x * dx + y * dy) / span;
        let next = 1 + stops[1..].partition_point(|s| f64::from(s.position) < t.clamp(0.0, 100.0));
        let (a, b) = (&stops[next - 1], &stops[next.min(stops.len() - 1)]);
        let f = ((t - f64::from(a.position)) / (f64::from(b.position) - f64::from(a.position))) as f32;
        let over = |s: &GradientStop| mix(*pixel, s.color, s.opacity as f32 / 100.0);
        *pixel = mix(over(a), over(b), f)
    }
}
