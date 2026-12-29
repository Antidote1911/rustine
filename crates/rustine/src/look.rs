//! Édition de la fenêtre du patch : blocs choisis, déplacés ou étirés, textes à modifier. Coordonnées du patch.

use rustine_core::model::PatchInfo;
use rustine_core::skin::*;
use rustine_render::{Field, Preview, TextField};
use serde_json::{Value, json};

const GRID: i32 = 8;
const LEFT: u8 = 1;
const RIGHT: u8 = 2;
const TOP: u8 = 4;
const BOTTOM: u8 = 8;

pub const TEXTS: [TextField; 8] = [
    TextField::Application,
    TextField::Caption,
    TextField::Url,
    TextField::Author,
    TextField::Date,
    TextField::ReleaseInfo,
    TextField::ScrollText,
    TextField::About,
];

/// Sans bloc : la fenêtre.
#[derive(Clone, Copy, Default)]
struct Grip {
    block: Option<Layer>,
    edges: u8,
}
struct Drag {
    grip: Grip,
    from: (i32, i32),
    start: Skin,
    moved: bool,
}

#[derive(Default)]
pub struct Look {
    /// Bits des calques choisis.
    pub selection: u32,
    pub selected: Option<Layer>,
    /// Pipette : couleur attendue.
    pub pick: Option<usize>,
    pub frame: Vec<u32>,
    preview: Option<Preview>,
    fields: Vec<Field>,
    drag: Option<Drag>,
    guides: [Vec<i32>; 2],
}

/// Ce qu'un geste demande ensuite.
#[derive(Default, PartialEq, Debug)]
pub enum After {
    #[default]
    Nothing,
    /// L'apparence a changé : une étape d'historique.
    Changed,
    /// Écrire dans ce texte.
    Edit(usize),
}

pub fn layer_name(s: &Skin, l: Layer) -> String {
    match s.layer_names.get(l).filter(|n| !n.is_empty()) {
        Some(n) => n.clone(),
        None if l == COPY_A || l == COPY_B || l >= BLOCKS => tr!("Copy %1", l - if l < BLOCKS { 4 } else { 5 }),
        None => tr!(["Title", "Scrolltext", "Fields", "Release Info", "Logo", "", "", "Buttons"][l]).into(),
    }
}
/// Un calque sans image n'existe pas encore.
pub fn present(s: &Skin, l: Layer) -> bool {
    l < s.layer_count() && if is_copy(l) { !s.pixels(l).is_empty() } else { l != LOGO || !s.logo_image.is_empty() }
}
fn shown(s: &Skin, l: Layer) -> bool {
    present(s, l) && !s.area(l).hidden
}
fn layers(s: &Skin) -> impl DoubleEndedIterator<Item = Layer> {
    s.order.iter().map(|&l| Layer::from(l))
}
fn inside(b: &Block, (x, y): (i32, i32)) -> bool {
    x >= b.x && y >= b.y && x < b.x + b.w && y < b.y + b.h
}
fn edges_at(b: &Block, (x, y): (i32, i32)) -> u8 {
    const NEAR: i32 = 4;
    let (r, l) = (b.x + b.w - 1, b.y + b.h - 1);
    if x < b.x - NEAR || y < b.y - NEAR || x > r + NEAR || y > l + NEAR {
        return 0;
    }
    let side = |v: i32, low: i32, high: i32, a, b| match () {
        _ if (v - low).abs() <= NEAR => a,
        _ if (v - high).abs() <= NEAR => b,
        _ => 0,
    };
    side(x, b.x, r, LEFT, RIGHT) | side(y, b.y, l, TOP, BOTTOM)
}
pub fn color_mut(s: &mut Skin, i: usize) -> &mut u32 {
    match i {
        0 => &mut s.accent,
        1 => &mut s.text,
        2 => &mut s.label,
        3 => &mut s.panel,
        4 => &mut s.top,
        _ => &mut s.bottom,
    }
}
fn rect(b: &Block) -> Value {
    json!([b.x, b.y, b.w, b.h])
}
/// Sans la musique, lourde à copier : sa présence suffit au dessin.
pub fn light(info: &mut PatchInfo) -> PatchInfo {
    let music = std::mem::take(&mut info.music);
    let copy = PatchInfo { music: music.first().copied().into_iter().collect(), ..info.clone() };
    info.music = music;
    copy
}

impl Look {
    pub fn select(&mut self, l: Option<Layer>) {
        self.selection = l.map_or(0, layer_bit);
        self.selected = l
    }
    /// L'apparence ou un texte a changé.
    pub fn rebuild(&mut self, info: &mut PatchInfo) {
        let info = light(info);
        self.preview = Some(Preview::new(&info));
        self.fields = Preview::fields(&info);
        let s = &info.skin;
        let visible = layers(s).filter(|&l| shown(s, l)).fold(0, |m, l| m | layer_bit(l));
        self.selection &= visible;
        self.selected = self.selected.filter(|&l| visible & layer_bit(l) != 0)
    }
    /// Redessine ; donne la taille.
    pub fn draw(&mut self, time: f64) -> (i32, i32) {
        let Some(p) = &mut self.preview else { return (0, 0) };
        let size = p.size();
        self.frame.clear();
        self.frame.extend(p.frame(time).iter().map(|c| c | 0xFF00_0000));
        size
    }
    /// La dernière image dessinée.
    pub fn snapshot(&self, s: &Skin) -> Pixels {
        Pixels { w: s.width as i32, h: s.height as i32, px: self.frame.clone() }
    }
    fn block_at(&self, s: &Skin, p: (i32, i32)) -> Option<Layer> {
        layers(s).rev().find(|&l| shown(s, l) && inside(s.area(l), p))
    }
    fn grip_at(&self, s: &Skin, p: (i32, i32)) -> Grip {
        let (w, h) = (s.width as i32, s.height as i32);
        if p.0 >= w || p.1 >= h {
            let edges = if p.0 >= w - 8 { RIGHT } else { 0 } | if p.1 >= h - 8 { BOTTOM } else { 0 };
            return Grip { block: None, edges };
        }
        if let Some(l) = self.selected {
            let edges = edges_at(s.area(l), p);
            if edges != 0 {
                return Grip { block: Some(l), edges };
            }
        }
        let block = self.block_at(s, p);
        Grip { block, edges: block.map_or(0, |l| edges_at(s.area(l), p)) }
    }
    fn field_at(&self, s: &Skin, p: (i32, i32), l: Layer) -> Option<usize> {
        if decorative(l) || is_copy(l) {
            return None;
        }
        self.fields.iter().position(|f| {
            let a = f.area;
            a.has(p.0, p.1) && inside(s.area(l), (a.x + a.w / 2, a.y + a.h / 2))
        })
    }
    pub fn cursor(&self, s: &Skin, p: (i32, i32)) -> &'static str {
        let g = self.grip_at(s, p);
        match g.edges {
            _ if self.pick.is_some() => "cross",
            e if e == LEFT | TOP || e == RIGHT | BOTTOM => "nwse",
            e if e == RIGHT | TOP || e == LEFT | BOTTOM => "nesw",
            LEFT | RIGHT => "horizontal",
            TOP | BOTTOM => "vertical",
            _ if g.block.is_some_and(|l| self.field_at(s, p, l).is_some()) => "text",
            _ if g.block.is_some() => "move",
            _ => "",
        }
    }

    pub fn press(&mut self, s: &mut Skin, p: (i32, i32), add: bool) -> After {
        if let Some(color) = self.pick {
            if p.0 >= 0 && p.1 >= 0 && p.0 < s.width as i32 && p.1 < s.height as i32 {
                self.pick = None;
                let seen = self.frame.get((p.1 * s.width as i32 + p.0) as usize).copied().unwrap_or(0);
                *color_mut(s, color) = seen & 0xFF_FFFF;
                return After::Changed;
            }
            return After::Nothing;
        }
        let g = self.grip_at(s, p);
        match g.block {
            Some(l) if add => {
                self.selection ^= layer_bit(l);
                let on = |l: &Layer| self.selection & layer_bit(*l) != 0;
                self.selected = Some(l).filter(on).or(layers(s).rfind(on))
            }
            _ => {
                self.select(g.block);
                let locked = g.block.is_some_and(|l| s.locked(l));
                if !locked && (g.block.is_some() || g.edges != 0) {
                    self.drag = Some(Drag { grip: g, from: p, start: s.clone(), moved: false })
                }
            }
        }
        After::Nothing
    }
    /// Vrai si l'apparence suit la souris.
    pub fn moved(&mut self, s: &mut Skin, p: (i32, i32), snap: bool, grid: bool) -> bool {
        let Some(d) = &mut self.drag else { return false };
        let by = (p.0 - d.from.0, p.1 - d.from.1);
        d.moved |= by.0.abs() + by.1.abs() >= 5;
        if !d.moved {
            return false;
        }
        self.guides = Default::default();
        let (start, grip) = (d.start.clone(), d.grip);
        let next = match grip.block {
            None => {
                let w = start.width as i32 + if grip.edges & RIGHT != 0 { by.0 } else { 0 };
                let h = start.height as i32 + if grip.edges & BOTTOM != 0 { by.1 } else { 0 };
                start.resized(w, h)
            }
            Some(l) => {
                let mut s = start;
                self.axis(&mut s, l, by.0, true, snap, grid);
                self.axis(&mut s, l, by.1, false, snap, grid);
                s.normalize();
                s
            }
        };
        if next == *s {
            return false;
        }
        *s = next;
        true
    }
    pub fn release(&mut self, s: &Skin) -> After {
        let Some(d) = self.drag.take() else { return After::Nothing };
        self.guides = Default::default();
        if d.moved {
            return if d.start == *s { After::Nothing } else { After::Changed };
        }
        let block = d.grip.block.filter(|_| d.grip.edges == 0);
        block.and_then(|l| self.field_at(&d.start, d.from, l)).map_or(After::Nothing, After::Edit)
    }
    /// Échap : la pipette, puis le geste en cours, puis le choix. Vrai si l'apparence est revenue.
    pub fn escape(&mut self, s: &mut Skin) -> bool {
        if self.pick.take().is_some() {
        } else if let Some(d) = self.drag.take() {
            self.guides = Default::default();
            *s = d.start;
            return true;
        } else {
            self.select(None)
        }
        false
    }
    /// Le calque que le clavier peut changer.
    pub fn movable(&self, s: &Skin) -> Option<Layer> {
        self.selected.filter(|&l| self.drag.is_none() && !s.locked(l))
    }

    /// Déplace ou étire sur un axe, en s'aimantant aux autres blocs, à la fenêtre et à la grille.
    fn axis(&mut self, s: &mut Skin, l: Layer, by: i32, horizontal: bool, snap: bool, grid: bool) {
        let Some(drag) = &self.drag else { return };
        let edges = drag.grip.edges;
        let (low, high) = if horizontal { (edges & LEFT, edges & RIGHT) } else { (edges & TOP, edges & BOTTOM) };
        if edges != 0 && low == 0 && high == 0 {
            return;
        }
        let total = if horizontal { s.width } else { s.height } as i32;
        let min = minimum_size(l, s.area(l));
        let min = if horizontal {
            min.0
        } else if l == BUTTONS {
            22
        } else {
            min.1
        };
        let mut lines = vec![0, 12, total / 2, total - 12, total];
        for o in layers(&drag.start).filter(|&o| o != l && shown(&drag.start, o)) {
            let b = drag.start.area(o);
            let (p, n) = if horizontal { (b.x, b.w) } else { (b.y, b.h) };
            lines.extend([p, p + n / 2, p + n])
        }
        if grid {
            lines.extend((GRID..total).step_by(GRID as usize))
        }
        let guides = &mut self.guides[usize::from(!horizontal)];
        let mut pull = |edges: &[i32]| {
            let best = edges.iter().flat_map(|e| lines.iter().map(move |l| (l - e, *l))).min_by_key(|x| x.0.abs());
            match best.filter(|b| snap && b.0.abs() < 6) {
                Some((by, line)) => {
                    guides.push(line);
                    by
                }
                None => 0,
            }
        };
        let b = s.area_mut(l);
        let (pos, len) = if horizontal { (&mut b.x, &mut b.w) } else { (&mut b.y, &mut b.h) };
        if edges == 0 {
            *pos += by;
            *pos += pull(&[*pos, *pos + *len / 2, *pos + *len]);
            *pos = (*pos).clamp(0, (total - *len).max(0))
        } else if low != 0 {
            let end = *pos + *len;
            *pos += by;
            *pos += pull(&[*pos]);
            *pos = (*pos).clamp(0, (end - min).max(0));
            *len = end - *pos
        } else {
            *len += by;
            *len += pull(&[*pos + *len]);
            *len = (*len).clamp(min, (total - *pos).max(min))
        }
    }

    pub fn field_count(&self) -> usize {
        self.fields.len()
    }
    /// Un texte modifiable et sa place.
    pub fn field(&self, i: usize, info: &mut PatchInfo) -> Value {
        let Some(f) = self.fields.get(i) else { return Value::Null };
        let kind = TEXTS.iter().position(|t| *t == f.text);
        json!({
            "kind": kind, "name": tr!(f.text.name()), "lines": f.lines, "area": [f.area.x, f.area.y, f.area.w, f.area.h],
            "centered": matches!(f.text, TextField::Caption | TextField::Application), "text": *f.text.of(info),
        })
    }
    /// Tout ce qui se dessine par-dessus la fenêtre du patch.
    pub fn decorations(&self, info: &mut PatchInfo, hover: Option<(i32, i32)>) -> Value {
        let fields: Vec<Value> = (0..self.fields.len()).map(|i| self.field(i, info)).collect();
        let s = &info.skin;
        let over = hover.filter(|_| self.drag.is_none()).and_then(|p| self.block_at(s, p)).filter(|&l| Some(l) != self.selected);
        let marked: Vec<Value> =
            layers(s).filter(|&l| Some(l) != self.selected && self.selection & layer_bit(l) != 0).map(|l| rect(s.area(l))).collect();
        let selected = self.selected.map(|l| {
            let lock = if s.locked(l) { format!(" · {}", tr!("Locked")) } else { String::new() };
            json!({"area": rect(s.area(l)), "name": layer_name(s, l) + &lock})
        });
        json!({
            "ink": s.text, "fields": fields, "hover": over.map(|l| rect(s.area(l))), "marked": marked, "selected": selected,
            "guides": self.guides, "sizing": self.drag.as_ref().is_some_and(|d| d.moved && d.grip.block.is_none()),
        })
    }

    /// Copie le calque choisi en une image à part.
    pub fn duplicate(&mut self, s: &mut Skin) -> bool {
        let (Some(l), Some(to)) = (self.selected, free_copy(s)) else { return false };
        if to >= s.layer_count() {
            s.extra_layers.push(ImageLayer::default())
        }
        s.order.retain(|&o| Layer::from(o) != to);
        s.order.insert(s.order.len() - 1, to as u8);
        let b = s.area(l).clone();
        *s.area_mut(to) = Block { x: b.x + 16, y: b.y + 16, ..b.clone() };
        *s.pixels_mut(to) = match l {
            LOGO => s.logo_image.clone(),
            l if is_copy(l) => s.pixels(l).clone(),
            _ => {
                let whole = self.snapshot(s);
                let line = |y: i32| &whole.px[(y * whole.w + b.x) as usize..][..b.w as usize];
                pack_image(&Pixels { w: b.w, h: b.h, px: (b.y..b.y + b.h).flat_map(line).copied().collect() })
            }
        };
        s.normalize();
        self.select(Some(to));
        true
    }
    /// Aligne (0 à 2) ou répartit (3) les blocs choisis.
    pub fn arrange(&self, s: &mut Skin, horizontal: bool, mode: usize) -> Result<(), String> {
        let place = |b: &Block| if horizontal { (b.x, b.w) } else { (b.y, b.h) };
        let mut all: Vec<Layer> = (0..s.layer_count()).filter(|&l| self.selection & layer_bit(l) != 0 && shown(s, l)).collect();
        all.sort_by_key(|&l| place(s.area(l)).0);
        let places: Vec<_> = all.iter().map(|&l| place(s.area(l))).collect();
        let (Some(start), Some(end)) = (places.iter().map(|p| p.0).min(), places.iter().map(|p| p.0 + p.1).max()) else { return Ok(()) };
        let occupied: i32 = places.iter().map(|p| p.1).sum();
        if mode == 3 && (all.len() < 3 || occupied > end - start) {
            return Err(tr!("Select at least three blocks with enough room.").into());
        }
        let gap = f64::from(end - start - occupied) / (all.len().max(2) - 1) as f64;
        let mut cursor = f64::from(start);
        for (l, (_, len)) in all.into_iter().zip(places) {
            let to = if mode == 3 { cursor.round() as i32 } else { start + (end - start - len) * mode as i32 / 2 };
            cursor += f64::from(len) + gap;
            let b = s.area_mut(l);
            *if horizontal { &mut b.x } else { &mut b.y } = to
        }
        Ok(())
    }
    pub fn can_arrange(&self, s: &Skin) -> bool {
        self.selection.count_ones() > 1 && self.selection & s.locks == 0
    }
}

/// Première place libre pour une copie graphique.
pub fn free_copy(s: &Skin) -> Option<Layer> {
    let used = layers(s).find(|&l| is_copy(l) && s.pixels(l).is_empty());
    used.or(Some(s.layer_count()).filter(|&n| n < MAX_LAYERS))
}
