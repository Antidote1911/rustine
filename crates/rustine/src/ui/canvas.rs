//! La fenêtre du patch en grandeur réelle : un clic modifie un texte, glisser déplace un bloc, ses bords l'étirent.

use super::kit::{Picture, color32, field};
use super::look::Look;
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::*;
use rustine_core::model::PatchInfo;
use rustine_core::skin::*;
use rustine_render::{Field, Preview, TextField};

/// Marge autour de la fenêtre, pour ses poignées.
const MARGIN: f32 = 14.0;
pub const GRID: i32 = 8;
const LEFT: u8 = 1;
const RIGHT: u8 = 2;
const TOP: u8 = 4;
const BOTTOM: u8 = 8;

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
struct Edit {
    field: Field,
    text: String,
    fresh: bool,
    /// Place à l\'écran : la souris y est au champ, pas à l\'aperçu.
    place: Rect,
}

pub struct Canvas {
    pub zoom: f32,
    /// Bits des calques choisis.
    pub selection: u32,
    pub selected: Option<Layer>,
    /// Pipette : couleur attendue.
    pub pick: Option<usize>,
    pub focused: bool,
    preview: Option<Preview>,
    fields: Vec<Field>,
    picture: Picture,
    frame: Vec<u32>,
    drag: Option<Drag>,
    guides: [Vec<i32>; 2],
    edit: Option<Edit>,
}
impl Default for Canvas {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            selection: 0,
            selected: None,
            pick: None,
            focused: false,
            preview: None,
            fields: vec![],
            picture: Picture::default(),
            frame: vec![],
            drag: None,
            guides: Default::default(),
            edit: None,
        }
    }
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
pub fn shown(s: &Skin, l: Layer) -> bool {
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
fn centered(f: TextField) -> bool {
    matches!(f, TextField::Caption | TextField::Application)
}
pub fn today() -> String {
    const MONTHS: [&str; 12] =
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let (y, m, d, _) = crate::ui::time::now();
    format!("{} {d:02}, {y}", MONTHS[m as usize - 1])
}

impl Canvas {
    pub fn select(&mut self, l: Option<Layer>) {
        self.selection = l.map_or(0, layer_bit);
        self.selected = l
    }
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    /// La dernière image dessinée.
    pub fn snapshot(&self, s: &Skin) -> Pixels {
        Pixels { w: s.width as i32, h: s.height as i32, px: self.frame.iter().map(|c| c | 0xFF00_0000).collect() }
    }
    /// L'apparence ou un texte a changé.
    pub fn rebuild(&mut self, info: &PatchInfo) {
        self.preview = Some(Preview::new(info));
        self.fields = Preview::fields(info);
        let s = &info.skin;
        let visible = layers(s).filter(|&l| shown(s, l)).fold(0, |m, l| m | layer_bit(l));
        self.selection &= visible;
        self.selected = self.selected.filter(|&l| visible & layer_bit(l) != 0)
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
    fn open(&mut self, i: usize, info: &mut PatchInfo) {
        let field = self.fields[i];
        self.edit = Some(Edit { field, text: field.text.of(info).clone(), fresh: true, place: Rect::NOTHING })
    }

    /// Déplace ou étire sur un axe, en s'aimantant aux autres blocs, à la fenêtre et à la grille.
    fn axis(&mut self, s: &mut Skin, l: Layer, by: i32, horizontal: bool, snap: bool, grid: bool) {
        let drag = self.drag.as_ref().unwrap();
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
}

impl Look {
    /// Valide la saisie en cours.
    pub fn commit(&mut self) {
        let Some(e) = self.canvas.edit.take() else { return };
        let text = if e.field.lines { e.text } else { e.text.trim().into() };
        let target = e.field.text.of(&mut self.info);
        if *target != text {
            *target = text;
            self.changed("")
        }
    }

    /// `alone` : aucun dialogue au-dessus.
    pub fn canvas_ui(&mut self, ui: &mut Ui, time: f64, grid: bool, alone: bool) {
        let zoom = self.canvas.zoom;
        let size = vec2(self.info.skin.width as f32, self.info.skin.height as f32);
        let whole = size * zoom + Vec2::splat(2.0 * MARGIN);
        let place = ui.available_size().max(whole);
        let (outer, response) = ui.allocate_exact_size(place, Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, tr!("Patcher window")));
        let ppp = ui.pixels_per_point();
        let corner = Rect::from_center_size(outer.center(), whole).min + Vec2::splat(MARGIN);
        let origin = pos2((corner.x * ppp).round() / ppp, (corner.y * ppp).round() / ppp);
        let at = |x: i32, y: i32| origin + vec2(x as f32, y as f32) * zoom;
        let boxed = |x, y, w, h| Rect::from_min_max(at(x, y), at(x + w, y + h));
        let area = |b: &Block| boxed(b.x, b.y, b.w, b.h);
        let logical = |p: Pos2| (((p.x - origin.x) / zoom).floor() as i32, ((p.y - origin.y) / zoom).floor() as i32);

        let ctx = ui.ctx().clone();
        let c = &mut self.canvas;
        if let Some(p) = &mut c.preview {
            let (w, h) = p.size();
            c.frame = p.frame(time).to_vec();
            c.picture.set(
                &ctx,
                w,
                h,
                &c.frame,
                if zoom * ppp >= 1.0 && (zoom * ppp).fract() == 0.0 { TextureOptions::NEAREST } else { TextureOptions::LINEAR },
            )
        }
        let p = ui.painter().clone();
        c.picture.paint(&p, Rect::from_min_size(origin, size * zoom), Color32::WHITE);

        // ------------------------------------------------ souris
        let typing = c.edit.as_ref().map_or(Rect::NOTHING, |e| e.place);
        let hover = response.contains_pointer().then(|| ui.input(|i| i.pointer.latest_pos())).flatten();
        let hover = hover.filter(|p| !typing.contains(*p)).map(logical);
        let (pressed, down, now, keys) =
            ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.latest_pos(), i.modifiers));
        if let Some(q) = hover {
            let factor = ui.input(|i| i.zoom_delta());
            if factor != 1.0 {
                c.zoom = (zoom * factor).clamp(0.5, 2.0)
            }
            let g = c.grip_at(&self.info.skin, q);
            let over_text = g.edges == 0 && g.block.is_some_and(|l| c.field_at(&self.info.skin, q, l).is_some());
            ctx.set_cursor_icon(match (c.pick, g.edges) {
                (Some(_), _) => CursorIcon::Crosshair,
                (_, e) if e == LEFT | TOP || e == RIGHT | BOTTOM => CursorIcon::ResizeNwSe,
                (_, e) if e == RIGHT | TOP || e == LEFT | BOTTOM => CursorIcon::ResizeNeSw,
                (_, LEFT | RIGHT) => CursorIcon::ResizeHorizontal,
                (_, TOP | BOTTOM) => CursorIcon::ResizeVertical,
                _ if over_text => CursorIcon::Text,
                _ if g.block.is_some() => CursorIcon::Move,
                _ => CursorIcon::Default,
            });
        }
        if let Some(q) = hover.filter(|_| pressed) {
            self.commit();
            response.request_focus();
            let s = &self.info.skin;
            let c = &mut self.canvas;
            if let Some(color) = c.pick {
                if q.0 >= 0 && q.1 >= 0 && q.0 < s.width as i32 && q.1 < s.height as i32 {
                    c.pick = None;
                    let seen = c.frame[(q.1 * s.width as i32 + q.0) as usize] & 0xFF_FFFF;
                    let mut s = s.clone();
                    *super::look::color_mut(&mut s, color) = seen;
                    self.apply(s, "")
                }
            } else {
                let g = c.grip_at(s, q);
                match g.block {
                    Some(l) if keys.command => {
                        c.selection ^= layer_bit(l);
                        let on = |l: &Layer| c.selection & layer_bit(*l) != 0;
                        c.selected = Some(l).filter(on).or(layers(s).rfind(on))
                    }
                    _ => {
                        c.select(g.block);
                        let locked = g.block.is_some_and(|l| s.locked(l));
                        if !locked && (g.block.is_some() || g.edges != 0) {
                            c.drag = Some(Drag { grip: g, from: q, start: s.clone(), moved: false })
                        }
                    }
                }
            }
        }
        if let (Some(d), Some(now)) = (&mut self.canvas.drag, now) {
            let q = logical(now);
            let by = (q.0 - d.from.0, q.1 - d.from.1);
            d.moved |= by.0.abs() + by.1.abs() >= 5;
            let (moved, grip) = (d.moved, d.grip);
            if moved && down {
                let c = &mut self.canvas;
                c.guides = Default::default();
                let start = c.drag.as_ref().unwrap().start.clone();
                let s = match grip.block {
                    None => {
                        let w = start.width as i32 + if grip.edges & RIGHT != 0 { by.0 } else { 0 };
                        let h = start.height as i32 + if grip.edges & BOTTOM != 0 { by.1 } else { 0 };
                        start.resized(w, h)
                    }
                    Some(l) => {
                        let mut s = start;
                        c.axis(&mut s, l, by.0, true, !keys.alt, grid);
                        c.axis(&mut s, l, by.1, false, !keys.alt, grid);
                        s.normalize();
                        s
                    }
                };
                if s != self.info.skin {
                    self.info.skin = s;
                    self.canvas.rebuild(&self.info)
                }
            }
            if !down {
                let c = &mut self.canvas;
                let d = c.drag.take().unwrap();
                c.guides = Default::default();
                if d.moved {
                    if d.start != self.info.skin {
                        self.changed("")
                    }
                } else if let Some(i) = d.grip.block.filter(|_| d.grip.edges == 0).and_then(|l| c.field_at(&d.start, d.from, l)) {
                    c.open(i, &mut self.info)
                }
            }
        }

        // ------------------------------------------------ clavier
        self.canvas.focused = response.has_focus();
        if response.has_focus() && alone {
            let lock = EventFilter { horizontal_arrows: true, vertical_arrows: true, escape: true, ..Default::default() };
            ui.memory_mut(|m| m.set_focus_lock_filter(response.id, lock));
            self.keys(ui)
        }
        self.decorations(ui, &p, &at, &area, hover, grid);
        self.text_edit(ui, &boxed, Rect::from_min_size(origin, size * zoom));
    }

    fn keys(&mut self, ui: &Ui) {
        let c = &mut self.canvas;
        let key = |m, k| ui.input_mut(|i| i.consume_key(m, k));
        if key(Modifiers::NONE, Key::Escape) {
            if c.pick.take().is_some() {
            } else if let Some(d) = c.drag.take() {
                c.guides = Default::default();
                self.info.skin = d.start;
                self.canvas.rebuild(&self.info)
            } else {
                c.select(None)
            }
            return;
        }
        let Some(l) = c.selected.filter(|&l| c.drag.is_none() && !self.info.skin.locked(l)) else { return };
        let mut by = (0, 0);
        for (k, x, y) in [(Key::ArrowLeft, -1, 0), (Key::ArrowRight, 1, 0), (Key::ArrowUp, 0, -1), (Key::ArrowDown, 0, 1)] {
            let n = i32::from(key(Modifiers::NONE, k)) + 10 * i32::from(key(Modifiers::SHIFT, k));
            by = (by.0 + x * n, by.1 + y * n)
        }
        let delete = key(Modifiers::NONE, Key::Delete);
        if by == (0, 0) && !delete {
            return;
        }
        let mut s = self.info.skin.clone();
        let b = s.area_mut(l);
        (b.x, b.y) = (b.x + by.0, b.y + by.1);
        if delete {
            b.hidden = true;
            if is_copy(l) {
                s.pixels_mut(l).clear();
                if let Some(n) = s.layer_names.get_mut(l) {
                    n.clear()
                }
            }
        }
        self.apply(s, if delete { "" } else { "arrows" })
    }

    fn decorations(
        &mut self,
        ui: &Ui,
        p: &Painter,
        at: &dyn Fn(i32, i32) -> Pos2,
        area: &dyn Fn(&Block) -> Rect,
        hover: Option<(i32, i32)>,
        grid: bool,
    ) {
        let (c, s) = (&self.canvas, &self.info.skin);
        let (w, h) = (s.width as i32, s.height as i32);
        let ink = color32(s.text);
        if grid && c.edit.is_none() {
            let dot = |x, y| Shape::rect_filled(Rect::from_min_size(at(x, y), Vec2::splat(1.0)), 0.0, ink.gamma_multiply(0.38));
            let step = GRID as usize;
            p.extend((0..h).step_by(step).flat_map(|y| (0..w).step_by(step).map(move |x| (x, y))).map(|(x, y)| dot(x, y)))
        }
        let font = TextStyle::Body.resolve(ui.style());
        let mut info = std::borrow::Cow::Borrowed(&self.info);
        for f in &c.fields {
            // Texte vide : signalé ici seulement. Le titre vide s'affiche « Patch », et About a son bouton.
            if matches!(f.text, TextField::About | TextField::Caption) || !f.text.of(info.to_mut()).is_empty() {
                continue;
            }
            let r = area(&block(f.area.x, f.area.y, f.area.w, f.area.h));
            let (place, align) = match f {
                f if centered(f.text) => (r.center(), Align2::CENTER_CENTER),
                f if f.lines => (r.min + vec2(8.0, 6.0), Align2::LEFT_TOP),
                _ => (r.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER),
            };
            p.text(place, align, format!("+ {}", tr!(f.text.name())), font.clone(), ink.gamma_multiply(0.47));
        }
        if c.edit.is_some() {
            return;
        }
        let outline = |r: Rect, dashed: bool| {
            // lisible sur toute couleur
            p.rect_stroke(r, 0.0, Stroke::new(3.0, Color32::from_black_alpha(160)), StrokeKind::Middle);
            let line = Stroke::new(1.0, Color32::WHITE);
            if dashed {
                let around = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                p.extend(Shape::dashed_line(&around, line, 4.0, 3.0));
            } else {
                p.rect_stroke(r, 0.0, line, StrokeKind::Middle);
            }
        };
        let handle = |at: Pos2| {
            p.rect(Rect::from_center_size(at, Vec2::splat(7.0)), 0.0, Color32::WHITE, Stroke::new(1.0, Color32::BLACK), StrokeKind::Inside);
        };
        if let Some(l) = hover.filter(|_| c.drag.is_none()).and_then(|q| c.block_at(s, q)).filter(|&l| Some(l) != c.selected) {
            outline(area(s.area(l)), true)
        }
        for l in layers(s).filter(|&l| Some(l) != c.selected && c.selection & layer_bit(l) != 0) {
            outline(area(s.area(l)), false)
        }
        if let Some(l) = c.selected {
            let r = area(s.area(l));
            outline(r, false);
            let m = r.center();
            for (x, y) in [
                (r.left(), r.top()),
                (m.x, r.top()),
                (r.right(), r.top()),
                (r.left(), m.y),
                (r.right(), m.y),
                (r.left(), r.bottom()),
                (m.x, r.bottom()),
                (r.right(), r.bottom()),
            ] {
                handle(pos2(x, y))
            }
            let lock = if s.locked(l) { format!(" · {}", tr!("Locked")) } else { String::new() };
            let text = p.layout_no_wrap(layer_name(s, l) + &lock, TextStyle::Small.resolve(ui.style()), Color32::WHITE);
            let size = text.size() + vec2(10.0, 4.0);
            let y = if s.area(l).y >= 18 { r.top() - size.y - 3.0 } else { r.top() + 3.0 };
            let tag = Rect::from_min_size(pos2(r.right() - size.x, y), size); // à droite : les textes sont à gauche
            p.rect_filled(tag, 2.0, Color32::from_black_alpha(190));
            p.galley(tag.min + vec2(5.0, 2.0), text, Color32::WHITE);
        }
        let guide = Stroke::new(1.0, Color32::from_rgb(255, 80, 200));
        for &x in &c.guides[0] {
            p.line_segment([at(x, 0), at(x, h)], guide);
        }
        for &y in &c.guides[1] {
            p.line_segment([at(0, y), at(w, y)], guide);
        }
        let off = vec2(5.0, 5.0);
        for q in [at(w, h / 2) + vec2(off.x, 0.0), at(w / 2, h) + vec2(0.0, off.y), at(w, h) + off] {
            handle(q)
        }
        if c.drag.as_ref().is_some_and(|d| d.grip.block.is_none()) {
            let r = Rect::from_center_size(at(w / 2, h / 2), vec2(100.0, 28.0));
            p.rect_filled(r, 3.0, Color32::from_black_alpha(200));
            p.text(r.center(), Align2::CENTER_CENTER, format!("{w} × {h}"), font, Color32::WHITE);
        }
    }

    fn text_edit(&mut self, ui: &mut Ui, boxed: &dyn Fn(i32, i32, i32, i32) -> Rect, window: Rect) {
        let Some(e) = &mut self.canvas.edit else { return };
        let f = e.field;
        let id = ui.scope_id().with(("texte", f.text.name()));
        let key = |m, k| ui.input_mut(|i| i.consume_key(m, k));
        if !e.fresh && !Popup::is_any_open(ui.ctx()) {
            if key(Modifiers::NONE, Key::Escape) {
                self.canvas.edit = None;
                return;
            }
            let (next, back) = (key(Modifiers::NONE, Key::Tab), key(Modifiers::SHIFT, Key::Tab));
            if next || back {
                self.commit(); // peut échanger le titre et l'application
                let c = &mut self.canvas;
                let n = c.fields.len();
                if let Some(i) = c.fields.iter().position(|g| g.text == f.text) {
                    c.open((i + if next { 1 } else { n - 1 }) % n, &mut self.info)
                }
                return;
            }
            if key(Modifiers::COMMAND, Key::Enter) || !f.lines && key(Modifiers::NONE, Key::Enter) {
                return self.commit();
            }
        }
        let mut r = boxed(f.area.x, f.area.y, f.area.w, f.area.h);
        if f.text == TextField::About {
            r = window.shrink2(vec2(30.0, 60.0)) // le bouton est trop petit : à la place de sa boîte
        }
        if !f.lines && r.height() < 26.0 || f.text == TextField::ScrollText {
            r = Rect::from_center_size(r.center(), vec2(r.width(), 28.0))
        }
        e.place = r;
        ui.painter().rect(
            r,
            2.0,
            Color32::from_rgb(11, 13, 24),
            Stroke::new(1.0, Color32::from_rgb(0x8F, 0xB8, 0xD8)),
            StrokeKind::Outside,
        );
        let mut inner = ui.new_child(UiBuilder::new().max_rect(r.shrink2(vec2(6.0, 4.0))));
        inner.set_clip_rect(r.intersect(ui.clip_rect()));
        let mut width = r.width() - 12.0;
        let mut now = false;
        if f.text == TextField::Date {
            let b = Rect::from_min_max(pos2(r.right() - 92.0, r.top() + 2.0), r.max - Vec2::splat(2.0));
            width -= 92.0;
            now = ui.put(b, Button::new(tr!("today")).small().sense(Sense::click())).clicked()
        }
        let edit = if f.lines { TextEdit::multiline(&mut e.text) } else { TextEdit::singleline(&mut e.text) };
        let edit = edit
            .id(id)
            .font(TextStyle::Monospace)
            .text_color(Color32::WHITE)
            .hint_text(tr!(f.text.name()))
            .frame(Frame::NONE)
            .desired_width(width)
            .align(match f {
                f if f.lines => Align2::LEFT_TOP,
                f if centered(f.text) => Align2::CENTER_CENTER,
                _ => Align2::LEFT_CENTER,
            });
        let response = if f.lines {
            let height = r.height() - 8.0;
            ScrollArea::vertical().max_height(height).show(&mut inner, |ui| field(ui, edit.min_size(vec2(0.0, height)))).inner
        } else {
            field(&mut inner, edit)
        };
        let lost = response.lost_focus();
        response.on_hover_text(if f.lines {
            tr!("Ctrl+Enter: done   Esc: cancel")
        } else {
            tr!("Enter: done   Tab: next text   Esc: cancel")
        });
        if now {
            e.text = today();
            ui.memory_mut(|m| m.request_focus(id))
        } else if e.fresh {
            e.fresh = false;
            ui.memory_mut(|m| m.request_focus(id));
            let mut state = text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            let end = CCursor::new(e.text.chars().count());
            let from = if f.lines { end } else { CCursor::new(0) };
            state.cursor.set_char_range(Some(CCursorRange::two(from, end)));
            state.store(ui.ctx(), id)
        } else if lost {
            self.commit()
        }
    }
}
