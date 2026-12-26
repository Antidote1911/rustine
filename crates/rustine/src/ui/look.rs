//! Panneau d'apparence : calque choisi, apparences toutes prêtes, couleurs, effets, images.

use super::canvas::{Canvas, layer_name, shown};
use super::kit::*;
use eframe::egui::*;
use rustine_core::model::PatchInfo;
use rustine_core::skin::*;
use rustine_render::Preview;
use std::path::PathBuf;

/// Ce que le panneau demande à la fenêtre principale.
pub enum Request {
    Undo,
    Redo,
    Layers,
    Fonts,
    Buttons,
    Progress,
    Gradient,
    Gallery,
    SaveSkin,
    OpenSkin(Option<PathBuf>),
    Image { logo: bool },
    ExportPresetImages,
    Alert(String),
}

const COLORS: [&str; 6] = ["Accent", "Text", "Labels", "Panels", "Background, top", "Background, bottom"];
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

const THUMB: Vec2 = vec2(92.0, 78.0);
#[derive(Default)]
struct Thumb {
    preview: Option<Preview>,
    picture: Picture,
    drawn: bool,
}
impl Thumb {
    fn draw(&mut self, ctx: &Context, time: f64) {
        let Some(p) = &mut self.preview else { return };
        let (w, h) = p.size();
        let k = (THUMB.x / w as f32).min(THUMB.y / h as f32) * ctx.pixels_per_point();
        let px = p.frame(time).iter().map(|c| c | 0xFF00_0000).collect();
        let small = scaled(&Pixels { w, h, px }, (w as f32 * k).round() as i32, (h as f32 * k).round() as i32);
        self.picture.set(ctx, small.w, small.h, &small.px, TextureOptions::LINEAR);
        self.drawn = true
    }
}

pub struct Look {
    /// Copie de travail, sans la musique : la fenêtre principale la reprend quand `edited` est rempli.
    pub info: PatchInfo,
    pub edited: Option<String>,
    pub canvas: Canvas,
    pub skins: Vec<PathBuf>,
    presets: Vec<Thumb>,
    texts: [String; 7],
    turn: usize,
}
impl Default for Look {
    fn default() -> Self {
        Self {
            info: PatchInfo::default(),
            edited: None,
            canvas: Canvas::default(),
            skins: vec![],
            presets: PRESET_NAMES.iter().map(|_| Thumb::default()).collect(),
            texts: Default::default(),
            turn: 0,
        }
    }
}

/// Première place libre pour une copie graphique.
fn free_copy(s: &Skin) -> Option<Layer> {
    let used = s.order.iter().map(|&l| Layer::from(l)).find(|&l| is_copy(l) && s.pixels(l).is_empty());
    used.or(Some(s.layer_count()).filter(|&n| n < MAX_LAYERS))
}

impl Look {
    pub fn set_info(&mut self, info: &PatchInfo) {
        let music = info.music.first().copied(); // sa présence suffit au dessin
        self.info = PatchInfo { music: music.into_iter().collect(), ..info.clone() };
        self.info.skin.normalize();
        self.canvas.rebuild(&self.info);
        let i = &self.info;
        let texts = [&i.application, &i.caption, &i.url, &i.author, &i.date, &i.release_info, &i.scroll_text].map(String::clone);
        if texts != self.texts || self.presets[0].preview.is_none() {
            for (k, t) in self.presets.iter_mut().enumerate() {
                let [application, caption, url, author, date, release_info, scroll_text] = texts.clone();
                let skin = Skin::preset(k);
                let info = PatchInfo { application, caption, url, author, date, release_info, scroll_text, skin, ..Default::default() };
                (t.preview, t.drawn) = (Some(Preview::new(&info)), false)
            }
            self.texts = texts
        }
    }
    pub fn forget(&mut self) {
        let zoom = self.canvas.zoom;
        self.canvas = Canvas::default();
        self.canvas.zoom = zoom
    }
    pub fn changed(&mut self, key: &str) {
        self.canvas.rebuild(&self.info);
        self.edited = Some(key.into())
    }
    /// Même clé à la suite : une seule étape d'historique.
    pub fn apply(&mut self, mut s: Skin, key: &str) {
        self.commit();
        s.normalize();
        if s != self.info.skin {
            self.info.skin = s;
            self.changed(key)
        }
    }

    /// Une miniature à la fois : moins de calcul.
    pub fn animate(&mut self, ctx: &Context, time: f64) {
        self.turn = (self.turn + 1) % self.presets.len();
        let turn = self.turn;
        for (i, t) in self.presets.iter_mut().enumerate() {
            if i == turn || !t.drawn {
                t.draw(ctx, time)
            }
        }
    }

    pub fn panel(&mut self, ui: &mut Ui, undo: bool, redo: bool) -> Option<Request> {
        let mut request = None;
        let mut s = self.info.skin.clone();
        let mut key = String::new();
        if ui.add(Button::new(tr!("Layers...")).min_size(vec2(ui.available_width(), 0.0))).clicked() {
            request = Some(Request::Layers)
        }
        if let Some(l) = self.canvas.selected {
            group(ui, "Selection", |ui| self.selection(ui, &mut s, l, &mut key, &mut request))
        }
        group(ui, "Ready-made looks", |ui| self.looks(ui, &mut s, undo, redo, &mut request));
        group(ui, "Look of the patcher window", |ui| Self::settings(ui, &mut s, &mut key, &mut request));
        group(ui, "Colors", |ui| self.colors(ui, &mut s, &mut key, &mut request));
        group(ui, "Pictures", |ui| Self::pictures(ui, &mut s, &mut key, &mut request));
        group(ui, "Shown", |ui| {
            ui.horizontal_wrapped(|ui| {
                for (name, b) in [("Title", &mut s.title), ("Fields", &mut s.fields), ("Scrolltext", &mut s.scroller)] {
                    let mut on = !b.hidden;
                    if check(ui, &mut on, name).changed() {
                        b.hidden = !on
                    }
                }
            })
        });
        if s != self.info.skin && !self.canvas.dragging() {
            self.apply(s, &key)
        }
        request
    }

    fn selection(&mut self, ui: &mut Ui, s: &mut Skin, l: Layer, key: &mut String, request: &mut Option<Request>) {
        ui.horizontal(|ui| {
            ui.strong(layer_name(s, l));
            let mut locked = s.locked(l);
            if check(ui, &mut locked, "Locked").changed() {
                s.locks ^= layer_bit(l)
            }
        });
        ui.add_enabled_ui(!s.locked(l), |ui| {
            let b = s.area_mut(l);
            Grid::new("place").num_columns(4).show(ui, |ui| {
                let fields = [("X", &mut b.x), ("Y", &mut b.y), (tr!("Width"), &mut b.w), (tr!("Height"), &mut b.h)];
                for (i, (name, v)) in fields.into_iter().enumerate() {
                    let r = ui.label(name);
                    let edit = DragValue::new(v).range(0..=MAX_WIDTH).update_while_editing(false);
                    if ui.add(edit).labelled_by(r.id).changed() {
                        *key = format!("place{l}{i}")
                    }
                    if i == 1 {
                        ui.end_row()
                    }
                }
            })
        });
        ui.horizontal(|ui| {
            let free = free_copy(s);
            if ui.add_enabled(free.is_some(), Button::new(tr!("Duplicate"))).clicked()
                && let Some(to) = free
            {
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
                        let whole = self.canvas.snapshot(s);
                        let line = |y: i32| &whole.px[(y * whole.w + b.x) as usize..][..b.w as usize];
                        pack_image(&Pixels { w: b.w, h: b.h, px: (b.y..b.y + b.h).flat_map(line).copied().collect() })
                    }
                };
                self.apply(s.clone(), "");
                self.canvas.select(Some(to))
            }
            let mask = self.canvas.selection;
            ui.add_enabled_ui(mask.count_ones() > 1 && mask & s.locks == 0, |ui| {
                ui.menu_button(tr!("Arrange"), |ui| {
                    let axes = [
                        ("Horizontal", ["Left", "Center", "Right", "Distribute"]),
                        ("Vertical", ["Top", "Center", "Bottom", "Distribute"]),
                    ];
                    for (axis, (name, modes)) in axes.into_iter().enumerate() {
                        ui.menu_button(tr!(name), |ui| {
                            for (mode, name) in modes.into_iter().enumerate() {
                                if ui.button(tr!(name)).clicked()
                                    && let Err(e) = arrange(s, mask, axis == 0, mode)
                                {
                                    *request = Some(Request::Alert(e.into()))
                                }
                            }
                        });
                    }
                })
            })
        });
        note(ui, "Ctrl+click to select multiple blocks.")
    }

    fn looks(&mut self, ui: &mut Ui, s: &mut Skin, undo: bool, redo: bool, request: &mut Option<Request>) {
        ui.columns(3, |columns| {
            for (i, t) in self.presets.iter().enumerate() {
                let ui = &mut columns[i % 3];
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let size = vec2(THUMB.x.min(ui.available_width()), THUMB.y);
                    let r = t.picture.show(ui, size).interact(Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, PRESET_NAMES[i]));
                    if r.hovered() {
                        ui.painter().rect_stroke(r.rect, 2.0, ui.visuals().selection.stroke, StrokeKind::Inside);
                    }
                    if r.clicked() {
                        *s = s.with_preset(i)
                    }
                    ui.small(PRESET_NAMES[i])
                });
            }
        });
        ui.horizontal(|ui| {
            ui.menu_button(tr!("My skins"), |ui| {
                if ui.button(tr!("Skin gallery...")).clicked() {
                    *request = Some(Request::Gallery)
                }
                ui.separator();
                for p in &self.skins {
                    if ui.button(p.file_stem().unwrap_or_default().to_string_lossy()).clicked() {
                        *request = Some(Request::OpenSkin(Some(p.clone())))
                    }
                }
                if !self.skins.is_empty() {
                    ui.separator();
                }
                if ui.button(tr!("Save this look...")).clicked() {
                    *request = Some(Request::SaveSkin)
                }
                if ui.button(tr!("Open a skin...")).clicked() {
                    *request = Some(Request::OpenSkin(None))
                }
            });
            if ui.add_enabled(undo, Button::new(tr!("Undo"))).clicked() {
                *request = Some(Request::Undo)
            }
            if ui.add_enabled(redo, Button::new(tr!("Redo"))).clicked() {
                *request = Some(Request::Redo)
            }
        });
    }

    fn settings(ui: &mut Ui, s: &mut Skin, key: &mut String, request: &mut Option<Request>) {
        let (mut w, mut h) = (s.width as i32, s.height as i32);
        row(ui, "Size", |ui| {
            let a = ui.add(DragValue::new(&mut w).range(MIN_WIDTH..=MAX_WIDTH).update_while_editing(false));
            ui.label("×");
            let b =
                ui.add(DragValue::new(&mut h).range(MIN_HEIGHT..=MAX_HEIGHT).update_while_editing(false)).accessible_name(tr!("Height"));
            if a.changed() || b.changed() {
                *s = s.resized(w, h);
                *key = "size".into()
            }
            a | b
        });
        row(ui, "Rendering", |ui| choice(ui, "style", &mut s.modern, &[(false, "Retro"), (true, "Modern")]));
        ui.add_enabled_ui(s.modern, |ui| {
            for (name, v, range, unit) in [
                ("Corner radius", &mut s.radius, 0..=18, " px"),
                ("Shadow strength", &mut s.shadow, 0..=100, " %"),
                ("Info padding", &mut s.padding, 4..=24, " px"),
                ("Button spacing", &mut s.button_gap, 0..=32, " px"),
            ] {
                if row(ui, name, |ui| spin(ui, v, range, unit)).changed() {
                    *key = name.into()
                }
            }
            ui.horizontal(|ui| {
                let name = if s.font_name.is_empty() { tr!("Font library").to_string() } else { s.font_name.clone() };
                if ui.add(Button::new(name).truncate().min_size(vec2(130.0, 0.0))).clicked() {
                    *request = Some(Request::Fonts)
                }
                if ui.add_enabled(!s.glyphs.is_empty(), Button::new(tr!("Default font"))).clicked() {
                    s.glyphs.clear();
                    s.font_name.clear();
                    (s.font_size, s.font_weight) = (13, 400)
                }
            })
        });
        ui.horizontal(|ui| {
            if ui.add_enabled(s.modern, Button::new(tr!("Customize buttons..."))).clicked() {
                *request = Some(Request::Buttons)
            }
            if ui.button(tr!("Progress bar...")).clicked() {
                *request = Some(Request::Progress)
            }
        });
        let effects: Vec<_> = Effect::ALL.iter().map(|e| (*e, EFFECT_NAMES[*e as usize])).collect();
        row(ui, "Background effect", |ui| choice(ui, "effect", &mut s.effect, &effects));
        if row(ui, "Panel opacity", |ui| ui.add(Slider::new(&mut s.opacity, 0..=100).suffix(" %"))).changed() {
            *key = "opacity".into()
        }
        check(ui, &mut s.bars, "Light bars behind the title");
    }

    fn colors(&mut self, ui: &mut Ui, s: &mut Skin, key: &mut String, request: &mut Option<Request>) {
        ui.columns(2, |ui| {
            for (i, name) in COLORS.into_iter().enumerate() {
                if color_button(&mut ui[i % 2], tr!(name), color_mut(s, i), None).changed() {
                    *key = name.into()
                }
            }
            ui[0].menu_button(tr!("Eyedropper"), |ui| {
                for (i, name) in COLORS.into_iter().enumerate() {
                    if ui.button(tr!(name)).clicked() {
                        self.canvas.pick = Some(i)
                    }
                }
            });
            if ui[1].button(tr!("Gradient...")).clicked() {
                *request = Some(Request::Gradient)
            }
        })
    }

    fn pictures(ui: &mut Ui, s: &mut Skin, key: &mut String, request: &mut Option<Request>) {
        ui.horizontal(|ui| {
            for (name, logo) in [("Background...", false), ("Logo...", true)] {
                if ui.button(tr!(name)).clicked() {
                    *request = Some(Request::Image { logo })
                }
                let image = if logo { &mut s.logo_image } else { &mut s.background };
                if ui.add_enabled(!image.is_empty(), Button::new("✖")).on_hover_text(tr!("Remove this picture")).clicked() {
                    image.clear()
                }
            }
        });
        ui.add_enabled_ui(!s.background.is_empty(), |ui| {
            if row(ui, "Background brightness", |ui| ui.add(Slider::new(&mut s.light, 0..=100).suffix(" %"))).changed() {
                *key = "light".into()
            }
        });
        if ui
            .button(tr!("Export preset images..."))
            .on_hover_text(tr!("Save all built-in backgrounds and logos as separate PNG files."))
            .clicked()
        {
            *request = Some(Request::ExportPresetImages)
        }
        let images = [&s.background, &s.logo_image, &s.glyphs, &s.image_a, &s.image_b];
        let bytes = images.iter().map(|i| i.len()).sum::<usize>() + s.extra_layers.iter().map(|l| l.pixels.len()).sum::<usize>();
        if bytes > 0 {
            ui.weak(tr!("Adds %1 KB to the patcher", bytes.div_ceil(1024)));
        }
    }
}

/// Aligne (0 à 2) ou répartit (3) les blocs choisis.
fn arrange(s: &mut Skin, mask: u32, horizontal: bool, mode: usize) -> Result<(), &'static str> {
    let place = |b: &Block| if horizontal { (b.x, b.w) } else { (b.y, b.h) };
    let mut all: Vec<Layer> = (0..s.layer_count()).filter(|&l| mask & layer_bit(l) != 0 && shown(s, l)).collect();
    all.sort_by_key(|&l| place(s.area(l)).0);
    let places: Vec<_> = all.iter().map(|&l| place(s.area(l))).collect();
    let (Some(start), Some(end)) = (places.iter().map(|p| p.0).min(), places.iter().map(|p| p.0 + p.1).max()) else { return Ok(()) };
    let occupied: i32 = places.iter().map(|p| p.1).sum();
    if mode == 3 && (all.len() < 3 || occupied > end - start) {
        return Err(tr!("Select at least three blocks with enough room."));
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
