//! Dialogues de l'apparence : calques, dégradé, boutons, barre de progression, polices, galerie, maquette.

use super::canvas::{layer_name, present};
use super::kit::*;
use crate::build::write_whole;
use crate::fonts::{Installed, bake_file, family_of};
use eframe::egui::*;
use rustine_core::json::{skin_from_json, skin_to_json};
use rustine_core::messages::Language;
use rustine_core::model::PatchInfo;
use rustine_core::payload::read_file;
use rustine_core::skin::*;
use rustine_render::{Pointer, Preview};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Aperçu fixe d'une apparence.
struct Sample {
    info: PatchInfo,
    drawn: Option<Skin>,
    picture: Picture,
    progress: bool,
}
impl Sample {
    fn new(info: &PatchInfo) -> Self {
        Self { info: info.clone(), drawn: None, picture: Picture::default(), progress: false }
    }
    fn show(&mut self, ui: &mut Ui, s: &Skin, size: Vec2) {
        if self.drawn.as_ref() != Some(s) {
            self.info.skin = s.clone();
            self.info.skin.normalize();
            let mut p = Preview::new(&self.info);
            if self.progress {
                p.show_progress(0.62)
            }
            let (w, h) = p.size();
            self.picture.set(ui.ctx(), w, h, p.frame(1.0), TextureOptions::LINEAR);
            self.drawn = Some(s.clone())
        }
        self.picture.show(ui, size);
    }
}

// ---------------------------------------------------------------- calques

pub struct LayersForm {
    skin: Skin,
    sample: Sample,
    /// Du premier plan au fond.
    rows: Vec<Layer>,
    selection: Selection,
    rename: Option<Dialog<String>>,
}
impl LayersForm {
    pub fn new(info: &PatchInfo, selected: Option<Layer>) -> Self {
        let skin = info.skin.clone();
        let rows: Vec<Layer> = skin.order.iter().rev().map(|&l| Layer::from(l)).filter(|&l| present(&skin, l)).collect();
        let mut selection = Selection::default();
        selection.set(rows.iter().position(|&l| Some(l) == selected).or(Some(0)));
        Self { skin, sample: Sample::new(info), rows, selection, rename: None }
    }
}
/// L'apparence, et le calque à choisir ensuite.
impl Form<(Skin, Option<Layer>)> for LayersForm {
    fn title(&self) -> String {
        tr!("Layers...").into()
    }
    fn width(&self) -> f32 {
        700.0
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let i = self.selection.current.unwrap_or(0).min(self.rows.len() - 1);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(240.0);
                ui.label(tr!("Front to back"));
                let (rows, s) = (&self.rows, &self.skin);
                let cell = |r: usize, c: usize| match c {
                    0 => layer_name(s, rows[r]),
                    _ if s.area(rows[r]).hidden => tr!("hidden").into(),
                    _ if s.locked(rows[r]) => tr!("Locked").into(),
                    _ => String::new(),
                };
                table(ui, "layers", &[("Name", 2.0), ("", 1.0)], rows.len(), &mut self.selection, false, 230.0, cell);
                let l = self.rows[i];
                ui.horizontal(|ui| {
                    let mut on = !self.skin.area(l).hidden;
                    if ui.add_enabled(l != INFO && l != BUTTONS, Checkbox::new(&mut on, tr!("Visible"))).changed() {
                        self.skin.area_mut(l).hidden = !on
                    }
                    let mut locked = self.skin.locked(l);
                    if check(ui, &mut locked, "Locked").changed() {
                        self.skin.locks ^= layer_bit(l)
                    }
                });
                ui.horizontal(|ui| {
                    // les boutons restent devant
                    let to =
                        [(tr!("Move up"), (i > 1).then(|| i - 1)), (tr!("Move down"), (i > 0 && i + 1 < self.rows.len()).then_some(i + 1))];
                    for (name, to) in to {
                        if ui.add_enabled(to.is_some(), Button::new(name)).clicked()
                            && let Some(to) = to
                        {
                            let at = |l: Layer| self.skin.order.iter().position(|&o| Layer::from(o) == l).unwrap();
                            let (a, b) = (at(self.rows[i]), at(self.rows[to]));
                            self.skin.order.swap(a, b);
                            self.rows.swap(i, to);
                            self.selection.set(Some(to))
                        }
                    }
                });
                if ui.button(tr!("Rename...")).clicked() {
                    self.rename = Some(Dialog::new(NameForm { title: "Rename...", text: layer_name(&self.skin, l) }))
                }
                if let Some(name) = child(&mut self.rename, ui.ctx(), cx) {
                    self.skin.layer_names.resize(self.skin.layer_count(), String::new());
                    self.skin.layer_names[l] = name.chars().take(64).collect()
                }
            });
            self.sample.show(ui, &self.skin, vec2(420.0, 330.0))
        });
    }
    fn check(&mut self, _: &mut Cx) -> Check<(Skin, Option<Layer>)> {
        let l = self.selection.current.map(|i| self.rows[i]).filter(|&l| !self.skin.area(l).hidden);
        Check::Done((self.skin.clone(), l))
    }
}

// ---------------------------------------------------------------- dégradé

pub struct GradientForm {
    skin: Skin,
    /// Avec les deux bouts.
    stops: Vec<GradientStop>,
    sample: Sample,
    selection: Selection,
}
impl GradientForm {
    pub fn new(info: &PatchInfo) -> Self {
        let s = info.skin.clone();
        let end = |position, color, opacity| GradientStop { position, color, opacity };
        let mut stops = vec![end(0, s.top, s.start_opacity)];
        stops.extend(s.stops.iter().cloned());
        stops.push(end(100, s.bottom, s.end_opacity));
        let mut selection = Selection::default();
        selection.set(Some(0));
        Self { skin: s, stops, sample: Sample::new(info), selection }
    }
}
/// Où insérer une couleur : après cette ligne, ou au premier endroit assez large.
fn room_after(stops: &[GradientStop], row: usize) -> usize {
    let wide = |i: usize| stops[i + 1].position - stops[i].position >= 2;
    let row = row.min(stops.len() - 2);
    if wide(row) { row } else { (0..stops.len() - 1).find(|&i| wide(i)).unwrap_or(row) }
}
impl Form<Skin> for GradientForm {
    fn title(&self) -> String {
        tr!("Gradient...").into()
    }
    fn width(&self) -> f32 {
        760.0
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        ui.horizontal_top(|ui| {
            self.sample.show(ui, &self.skin, vec2(440.0, 340.0));
            ui.vertical(|ui| {
                row(ui, "Direction", |ui| ui.add(DragValue::new(&mut self.skin.angle).range(0..=359).suffix("°")))
                    .on_hover_text(tr!("0° left to right, 90° top to bottom"));
                check(ui, &mut self.skin.gradient_over_image, "Overlay on background image");
                let stops = &self.stops;
                let cell = |r: usize, c: usize| match c {
                    0 => format!("{} %", stops[r].position),
                    1 => format!("#{:06X}", stops[r].color),
                    _ => format!("{} %", stops[r].opacity),
                };
                let columns = [("Position", 1.0), ("Color", 1.2), ("Opacity", 1.0)];
                table(ui, "stops", &columns, stops.len(), &mut self.selection, false, 130.0, cell);
                let i = self.selection.current.unwrap_or(0);
                let middle = i > 0 && i + 1 < self.stops.len();
                ui.horizontal(|ui| {
                    if ui.add_enabled(self.stops.len() < 101, Button::new(tr!("Add stop"))).clicked() {
                        let at = room_after(&self.stops, i);
                        let (a, b) = (&self.stops[at], &self.stops[at + 1]);
                        let half = |shift: u32| (((a.color >> shift & 255) + (b.color >> shift & 255)) / 2) << shift;
                        let stop = GradientStop {
                            position: (a.position + b.position) / 2,
                            color: half(16) | half(8) | half(0),
                            opacity: (a.opacity + b.opacity) / 2,
                        };
                        self.stops.insert(at + 1, stop);
                        self.selection.set(Some(at + 1))
                    } else if ui.add_enabled(middle, Button::new(tr!("Remove"))).clicked() {
                        self.stops.remove(i);
                        self.selection.set(Some(i - 1))
                    }
                });
                let i = self.selection.current.unwrap_or(0);
                let middle = i > 0 && i + 1 < self.stops.len();
                let range = if middle { self.stops[i - 1].position + 1..=self.stops[i + 1].position - 1 } else { 0..=100 };
                let stop = &mut self.stops[i];
                ui.add_enabled_ui(middle, |ui| row(ui, "Position", |ui| spin(ui, &mut stop.position, range, " %")));
                row(ui, "Opacity", |ui| spin(ui, &mut stop.opacity, 0..=100, " %"));
                color_button(ui, tr!("Color"), &mut stop.color, None);
            })
        });
        let (first, last) = (&self.stops[0], &self.stops[self.stops.len() - 1]);
        let s = &mut self.skin;
        (s.top, s.start_opacity, s.bottom, s.end_opacity) = (first.color, first.opacity, last.color, last.opacity);
        s.stops = self.stops[1..self.stops.len() - 1].to_vec()
    }
    fn check(&mut self, _: &mut Cx) -> Check<Skin> {
        Check::Done(self.skin.clone())
    }
}

// ---------------------------------------------------------------- boutons et barre

/// 0 : automatique.
fn auto_size(ui: &mut Ui, v: &mut u32, most: u32, name: String) {
    let show = |n: f64, _: std::ops::RangeInclusive<usize>| if n == 0.0 { "Auto".to_string() } else { format!("{n}") };
    ui.add(DragValue::new(v).range(0..=most).custom_formatter(show)).accessible_name(name);
}

pub struct ButtonsForm(pub Skin);
impl Form<Skin> for ButtonsForm {
    fn title(&self) -> String {
        tr!("Customize buttons...").into()
    }
    fn width(&self) -> f32 {
        800.0
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        const ICONS: [&str; 12] = ["", "▶", "■", "←", "→", "↑", "↓", "•", "♪", "+", "?", "×"];
        // La police à chasse fixe fournie par egui contient les quatre flèches.
        let symbol = |icon: &str| RichText::new(icon).monospace().size(16.0);
        let s = &mut self.0;
        let accent = s.accent;
        Grid::new("buttons").num_columns(10).striped(true).show(ui, |ui| {
            ui.label("");
            for name in ["Label", "Icon", "Color", "Solid", "Width", "Height", "Hover", "Pressed", "Disabled"] {
                ui.strong(tr!(name));
            }
            ui.end_row();
            for (i, name) in ["Patch", "Restore", "About", "Exit"].into_iter().enumerate() {
                ui.push_id(i, |ui| ui.label(name));
                let a = s.action_mut(i);
                let edit = TextEdit::singleline(&mut a.label).hint_text(name).char_limit(40);
                ui.add_sized([120.0, 20.0], |ui: &mut Ui| field(ui, edit));
                ComboBox::from_id_salt(("icon", i))
                    .width(44.0)
                    .selected_text(symbol(&a.icon))
                    .show_ui(ui, |ui| {
                        for icon in ICONS {
                            ui.selectable_value(&mut a.icon, icon.into(), symbol(icon));
                        }
                    })
                    .response
                    .accessible_name(format!("{name} {}", tr!("Icon")));
                color_button(ui, &format!("{name} {}", tr!("Color")), &mut a.color, Some(accent));
                ui.checkbox(&mut a.solid, "").accessible_name(format!("{name} {}", tr!("Solid")));
                auto_size(ui, &mut a.width, 1200, format!("{name} {}", tr!("Width")));
                auto_size(ui, &mut a.height, 900, format!("{name} {}", tr!("Height")));
                let states = s.states_mut(i);
                for (state, c) in [("Hover", &mut states.hover), ("Pressed", &mut states.pressed), ("Disabled", &mut states.disabled)] {
                    color_button(ui, &format!("{name} {}", tr!(state)), c, Some(accent));
                }
                ui.end_row()
            }
        });
        note(ui, "Right-click to restore automatic color.");
        note(ui, "Dimensions are limited to each button's space.")
    }
    fn check(&mut self, _: &mut Cx) -> Check<Skin> {
        for i in 0..4 {
            let a = self.0.action_mut(i);
            a.label = a.label.trim().into()
        }
        Check::Done(self.0.clone())
    }
}

pub struct ProgressForm {
    skin: Skin,
    sample: Sample,
}
impl ProgressForm {
    pub fn new(info: &PatchInfo) -> Self {
        Self { skin: info.skin.clone(), sample: Sample { progress: true, ..Sample::new(info) } }
    }
}
impl Form<Skin> for ProgressForm {
    fn title(&self) -> String {
        tr!("Progress bar...").into()
    }
    fn width(&self) -> f32 {
        780.0
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(330.0);
                let accent = self.skin.accent;
                let p = &mut self.skin.progress;
                let mut on = !p.hidden;
                check(ui, &mut on, "Show the progress bar");
                p.hidden = !on;
                row(ui, "Position", |ui| choice(ui, "position", &mut p.top, &[(false, "Bottom"), (true, "Top")]));
                let styles = [(ProgressStyle::Solid, "Solid"), (ProgressStyle::Striped, "Striped"), (ProgressStyle::Segments, "Segments")];
                row(ui, "Style", |ui| choice(ui, "style", &mut p.style, &styles));
                let texts = [
                    (ProgressText::None, "Nothing"),
                    (ProgressText::Operation, "Operation"),
                    (ProgressText::Percent, "Percentage"),
                    (ProgressText::Both, "Operation and percentage"),
                ];
                row(ui, "Text", |ui| choice(ui, "text", &mut p.text, &texts));
                row(ui, "Height", |ui| spin(ui, &mut p.height, 2..=24, " px"));
                row(ui, "Fill", |ui| color_button(ui, tr!("Fill"), &mut p.fill, Some(accent)));
                row(ui, "Track", |ui| color_button(ui, tr!("Track"), &mut p.track, Some(accent)));
                note(
                    ui,
                    "The bar appears in the Log tab while the patch runs. If the panel is too small, its text is hidden first, then the bar.",
                )
            });
            self.sample.show(ui, &self.skin, vec2(420.0, 330.0))
        });
    }
    fn check(&mut self, _: &mut Cx) -> Check<Skin> {
        Check::Done(self.skin.clone())
    }
}

// ---------------------------------------------------------------- polices

pub struct FontForm {
    skin: Skin,
    sample: Sample,
    installed: Rc<Installed>,
    files: Vec<PathBuf>,
    /// Rien : une police installée.
    file: Option<PathBuf>,
    family: String,
    search: String,
    /// Ce qui a été dessiné, et le nom de la police si elle convient.
    drawn: Option<(Option<PathBuf>, String, u32, u32)>,
    status: Option<String>,
    picker: Picker,
}
impl FontForm {
    pub fn new(info: &PatchInfo, installed: Rc<Installed>, cx: &Cx) -> Self {
        let mut demo = info.clone();
        if demo.application.is_empty() {
            demo.application = "Rustine".into()
        }
        if demo.release_info.is_empty() {
            demo.release_info = "Aa Bb Cc   Éé Àà Ññ Üü   0123456789".into()
        }
        let name = &info.skin.font_name;
        let files: Vec<PathBuf> = cx.settings.fonts.iter().filter(|f| f.is_file()).cloned().collect();
        let file = files.iter().find(|f| !name.is_empty() && family_of(f).as_ref() == Some(name)).cloned();
        let known = installed.families.iter().find(|f| *f == name).or(installed.families.first());
        let family = known.cloned().unwrap_or_default();
        let (skin, sample, picker) = (info.skin.clone(), Sample::new(&demo), Picker::default());
        Self { skin, sample, installed, files, file, family, search: String::new(), drawn: None, status: None, picker }
    }
}
impl Form<Skin> for FontForm {
    fn title(&self) -> String {
        tr!("Font library").into()
    }
    fn width(&self) -> f32 {
        620.0
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let name = |f: &Option<PathBuf>| match f {
            Some(f) => rustine_core::paths::file_name(f),
            None => tr!("Installed fonts").into(),
        };
        row(ui, "Source", |ui| {
            let shown = name(&self.file);
            let box_ = ComboBox::from_id_salt("source").width(260.0).selected_text(shown).show_ui(ui, |ui| {
                for f in std::iter::once(None).chain(self.files.iter().cloned().map(Some)) {
                    let text = name(&f);
                    ui.selectable_value(&mut self.file, f, text);
                }
            });
            box_.response
        });
        ui.add_enabled_ui(self.file.is_none(), |ui| {
            row(ui, "Family", |ui| {
                ComboBox::from_id_salt("family")
                    .width(260.0)
                    .selected_text(&self.family)
                    .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                    .show_ui(ui, |ui| {
                        ui.add(TextEdit::singleline(&mut self.search).hint_text(tr!("Search...")));
                        let wanted = self.search.to_lowercase();
                        for f in self.installed.families.iter().filter(|f| f.to_lowercase().contains(&wanted)) {
                            if ui.selectable_label(*f == self.family, f).clicked() {
                                self.family = f.clone();
                                ui.close()
                            }
                        }
                    })
                    .response
            })
        });
        row(ui, "Size", |ui| spin(ui, &mut self.skin.font_size, 8..=16, " px"));
        row(ui, "Weight", |ui| ui.add(Slider::new(&mut self.skin.font_weight, 100..=900).step_by(100.0)));
        ui.horizontal(|ui| {
            if ui.button(tr!("Import font...")).clicked() {
                self.picker.open(ui.ctx(), cx, Want::File, "Import font...", "fonts", "OpenType / TrueType (*.otf *.ttf *.OTF *.TTF)")
            }
            if ui.add_enabled(self.file.is_some(), Button::new(tr!("Remove from library"))).clicked() {
                let gone = self.file.take();
                self.files.retain(|f| Some(f) != gone.as_ref())
            }
        });
        if let Some(f) = self.picker.poll_one(cx) {
            if !self.files.contains(&f) {
                self.files.push(f.clone())
            }
            self.file = Some(f)
        }
        let now = (self.file.clone(), self.family.clone(), self.skin.font_size, self.skin.font_weight);
        if self.drawn.as_ref() != Some(&now) {
            self.status = match &self.file {
                Some(f) => bake_file(f, &mut self.skin),
                None => self.installed.bake(&self.family, &mut self.skin),
            };
            self.drawn = Some(now)
        }
        match &self.status {
            Some(name) => {
                self.sample.show(ui, &self.skin, vec2(ui.available_width(), 340.0));
                ui.label(name)
            }
            None => ui.label(tr!("Choose a font with Latin characters.")),
        };
    }
    fn check(&mut self, cx: &mut Cx) -> Check<Skin> {
        if self.status.is_none() {
            return bad("Choose a font with Latin characters.");
        }
        cx.settings.fonts = self.files.clone();
        Check::Done(self.skin.clone())
    }
}

// ---------------------------------------------------------------- galerie

struct Card {
    /// « preset:3 », ou un chemin : clé des favoris et des catégories.
    key: String,
    name: String,
    skin: Skin,
    sample: Sample,
}
pub struct Gallery {
    info: PatchInfo,
    folder: PathBuf,
    cards: Vec<Card>,
    selected: Option<usize>,
    search: String,
    category: String,
    favorites: bool,
    import: Picker,
    rename: Option<Dialog<String>>,
    classify: Option<Dialog<String>>,
    accept: bool,
}
pub fn skin_files(folder: &Path) -> Vec<PathBuf> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path());
    let mut out: Vec<_> = files.filter(|p| rustine_core::json::is_skin_file(p)).collect();
    out.sort();
    out
}
pub fn read_skin(p: &Path) -> Result<Skin, String> {
    let data = read_file(p).ok_or_else(|| format!("{}{}", tr!("Can't access file!\n"), p.display()))?;
    skin_from_json(&data).ok_or(tr!("This is not a Rustine skin.").into())
}
pub fn write_skin(p: &Path, s: &Skin) -> std::io::Result<()> {
    std::fs::create_dir_all(rustine_core::paths::parent(p))?;
    write_whole(p, &skin_to_json(s), false)
}

/// Un dossier neuf à chaque export pour ne jamais écraser les retouches.
pub fn export_preset_images(parent: &Path) -> Result<PathBuf, String> {
    let mut folder = parent.join("Rustine-skins");
    for n in 2.. {
        match std::fs::create_dir(&folder) {
            Ok(()) => break,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => folder = parent.join(format!("Rustine-skins ({n})")),
            Err(e) => return Err(format!("{}\n{e}", folder.display())),
        }
    }
    for (i, name) in PRESET_NAMES.iter().enumerate() {
        let skin = Skin::preset(i);
        for (part, data) in [("background", skin.background), ("logo", skin.logo_image)] {
            if data.is_empty() {
                continue;
            }
            let path = folder.join(format!("{name}-{part}.png"));
            let pixels = unpack_image(&data).ok_or_else(|| tr!("This picture can't be read.").to_string())?;
            // De 0xAARRGGBB aux quatre octets RGBA, sans fond ni effets du rendu.
            let rgba: Vec<u8> = pixels.px.iter().flat_map(|c| c.rotate_left(8).to_be_bytes()).collect();
            image::save_buffer(&path, &rgba, pixels.w as u32, pixels.h as u32, image::ExtendedColorType::Rgba8)
                .map_err(|e| format!("{}\n{e}", path.display()))?;
        }
    }
    Ok(folder)
}

impl Gallery {
    pub fn new(info: &PatchInfo, folder: PathBuf) -> Self {
        let mut g = Self {
            info: info.clone(),
            folder,
            cards: vec![],
            selected: None,
            search: String::new(),
            category: String::new(),
            favorites: false,
            import: Picker::default(),
            rename: None,
            classify: None,
            accept: false,
        };
        g.refresh("");
        g
    }
    fn refresh(&mut self, key: &str) {
        let presets = PRESET_NAMES
            .iter()
            .enumerate()
            .map(|(i, n)| (format!("preset:{}", PRESET_IDS[i]), n.to_string(), self.info.skin.with_preset(i)));
        let mine = skin_files(&self.folder).into_iter().filter_map(|p| {
            let name = p.file_stem()?.to_string_lossy().into_owned();
            Some((rustine_core::paths::text(&p), name, read_skin(&p).ok()?))
        });
        let card = |(key, name, skin)| Card { key, name, skin, sample: Sample::new(&self.info) };
        self.cards = presets.chain(mine).map(card).collect();
        self.selected = self.cards.iter().position(|c| c.key == key)
    }
    fn visible(&self, cx: &Cx) -> Vec<usize> {
        let wanted = self.search.trim().to_lowercase();
        let fits = |c: &&Card| {
            let tag = cx.settings.categories.get(&c.key).map_or("", String::as_str);
            let group = match &*self.category {
                "" => true,
                "builtin" => c.key.starts_with("preset:"),
                "local" => !c.key.starts_with("preset:"),
                "modern" => c.skin.modern,
                "retro" => !c.skin.modern,
                other => other.strip_prefix("tag:") == Some(tag),
            };
            group
                && (!self.favorites || cx.settings.favorites.contains(&c.key))
                && format!("{} {tag}", c.name).to_lowercase().contains(&wanted)
        };
        self.cards.iter().enumerate().filter(|(_, c)| fits(c)).map(|(i, _)| i).collect()
    }
    fn filters(&mut self, ui: &mut Ui, cx: &Cx) {
        ui.horizontal(|ui| {
            field(ui, TextEdit::singleline(&mut self.search).desired_width(300.0).hint_text(tr!("Search skins...")));
            let mut groups = vec![
                (String::new(), tr!("All categories").to_string()),
                ("builtin".into(), tr!("Built-in").into()),
                ("local".into(), tr!("My skins").into()),
                ("modern".into(), tr!("Modern").into()),
                ("retro".into(), tr!("Retro").into()),
            ];
            let tags: std::collections::BTreeSet<_> = cx.settings.categories.values().collect();
            groups.extend(tags.into_iter().map(|t| (format!("tag:{t}"), t.clone())));
            let shown = groups.iter().find(|g| g.0 == self.category).map_or(groups[0].1.clone(), |g| g.1.clone());
            ComboBox::from_id_salt("category").width(170.0).selected_text(shown).show_ui(ui, |ui| {
                for (key, name) in groups {
                    ui.selectable_value(&mut self.category, key, name);
                }
            });
            check(ui, &mut self.favorites, "Favorites")
        });
    }
    fn actions(&mut self, ui: &mut Ui, cx: &mut Cx) {
        ui.horizontal(|ui| {
            if ui.button(tr!("Import...")).clicked() {
                self.import.open(ui.ctx(), cx, Want::File, "Import...", "skins", &format!("{} (*.rustineskin *.nopiskin)", tr!("Skin")))
            }
            let Some(c) = self.selected.map(|i| &self.cards[i]) else { return };
            if ui.add_enabled(!c.key.starts_with("preset:"), Button::new(tr!("Rename..."))).clicked() {
                self.rename = Some(Dialog::new(NameForm { title: "Rename...", text: c.name.clone() }))
            }
            let all = &mut cx.settings.favorites;
            let mut on = all.contains(&c.key);
            if ui.toggle_value(&mut on, format!("★ {}", tr!("Favorite"))).changed() {
                all.retain(|k| *k != c.key);
                if on {
                    all.push(c.key.clone())
                }
            }
            if ui.button(tr!("Category...")).clicked() {
                let text = cx.settings.categories.get(&c.key).cloned().unwrap_or_default();
                self.classify = Some(Dialog::new(NameForm { title: "Category...", text }))
            }
        });
        if let Some(p) = self.import.poll_one(cx) {
            let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let place =
                |n: usize| self.folder.join(if n == 1 { format!("{name}.rustineskin") } else { format!("{name} ({n}).rustineskin") });
            let to = (1..).map(place).find(|p| !p.exists()).unwrap();
            match read_skin(&p).and_then(|s| write_skin(&to, &s).map_err(|e| e.to_string())) {
                Ok(()) => {
                    (self.search, self.category, self.favorites) = Default::default();
                    self.refresh(&rustine_core::paths::text(&to))
                }
                Err(e) => cx.alert(e),
            }
        }
        if let (Some(name), Some(i)) = (child(&mut self.rename, ui.ctx(), cx), self.selected) {
            let old = self.cards[i].key.clone();
            let to = self.folder.join(format!("{name}.rustineskin"));
            if name.contains(['/', '\\']) || name.starts_with('.') {
                cx.alert(tr!("Invalid name."))
            } else if !name.is_empty() && name != self.cards[i].name {
                if to.exists() {
                    return cx.alert(tr!("A skin already has this name."));
                }
                match std::fs::rename(&old, &to) {
                    Ok(()) => {
                        let new = rustine_core::paths::text(&to);
                        if let Some(k) = cx.settings.favorites.iter_mut().find(|k| **k == old) {
                            *k = new.clone()
                        }
                        if let Some(tag) = cx.settings.categories.remove(&old) {
                            cx.settings.categories.insert(new.clone(), tag);
                        }
                        self.refresh(&new)
                    }
                    Err(e) => cx.alert(e.to_string()),
                }
            }
        }
        if let (Some(tag), Some(i)) = (child(&mut self.classify, ui.ctx(), cx), self.selected) {
            let key = self.cards[i].key.clone();
            if tag.is_empty() {
                cx.settings.categories.remove(&key);
            } else {
                cx.settings.categories.insert(key, tag.chars().take(40).collect());
            }
        }
    }
}
impl Form<Skin> for Gallery {
    fn title(&self) -> String {
        tr!("Skin gallery...").into()
    }
    fn width(&self) -> f32 {
        830.0
    }
    fn save_label(&self) -> &'static str {
        "Apply"
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        self.filters(ui, cx);
        let visible = self.visible(cx);
        self.selected = self.selected.filter(|i| visible.contains(i));
        let card = vec2(194.0, 158.0);
        let height = 3.0 * card.y + 2.0 * ui.spacing().item_spacing.y;
        ScrollArea::vertical().id_salt("cards").max_height(height).min_scrolled_height(height).auto_shrink(false).show(ui, |ui| {
            for line in visible.chunks(4) {
                ui.horizontal(|ui| {
                    for &i in line {
                        let c = &mut self.cards[i];
                        let star = if cx.settings.favorites.contains(&c.key) { "★ " } else { "" };
                        let on = self.selected == Some(i);
                        let (place, r) = ui.allocate_exact_size(card, Sense::click());
                        if on {
                            ui.painter().rect_filled(place, 3.0, ui.visuals().selection.bg_fill);
                        }
                        ui.scope_builder(UiBuilder::new().max_rect(place.shrink(5.0)).layout(Layout::top_down(Align::Center)), |ui| {
                            c.sample.show(ui, &c.skin, vec2(184.0, 128.0));
                            ui.add(Label::new(format!("{star}{}", c.name)).truncate().selectable(false))
                        });
                        r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, &c.name));
                        if r.clicked() {
                            self.selected = Some(i)
                        }
                        self.accept |= r.double_clicked()
                    }
                });
            }
        });
        self.actions(ui, cx)
    }
    fn accepted(&self) -> bool {
        self.accept
    }
    fn check(&mut self, _: &mut Cx) -> Check<Skin> {
        self.accept = false;
        match self.selected {
            Some(i) => Check::Done(self.cards[i].skin.clone()),
            None => Check::Bad(String::new()),
        }
    }
}

// ---------------------------------------------------------------- maquette

/// Le patch tel qu'il s'affichera, avec une exécution fictive.
pub struct Demo {
    preview: Preview,
    picture: Picture,
    start: f64,
    language: Option<Language>,
    disabled: bool,
}
impl Demo {
    pub fn new(info: &PatchInfo) -> Self {
        Self { preview: Preview::new(info), picture: Picture::default(), start: -1.0, language: None, disabled: false }
    }
    /// Vrai pour fermer.
    pub fn show(&mut self, ctx: &Context) -> bool {
        let (w, h) = self.preview.size();
        let size = vec2(w as f32, h as f32);
        let r = modal(ctx, Id::unique("demo"), tr!("Preview only. No files will be changed."), size.x.max(420.0), |ui| {
            const LANGUAGES: [(Option<Language>, &str); 5] = [
                (None, "System language"),
                (Some(Language::English), "English"),
                (Some(Language::French), "Français"),
                (Some(Language::German), "Deutsch"),
                (Some(Language::Spanish), "Español"),
            ];
            if row(ui, "Preview language", |ui| choice(ui, "language", &mut self.language, &LANGUAGES)).changed() {
                self.preview.set_language(self.language)
            }
            if check(ui, &mut self.disabled, "Preview disabled buttons").changed() {
                self.preview.disable_buttons(self.disabled)
            }
            let time = ui.input(|i| i.time);
            if self.start < 0.0 {
                self.start = time
            }
            let most = ctx.content_rect().size() - vec2(80.0, 190.0);
            let mut stay = true;
            ScrollArea::both().max_width(most.x).max_height(most.y).show(ui, |ui| {
                let (r, response) = ui.allocate_exact_size(size, Sense::click());
                let (at, pressed, released) =
                    ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_pressed(), i.pointer.primary_released()));
                let (x, y) = match at.filter(|_| response.contains_pointer()) {
                    Some(p) => ((p.x - r.left()) as i32, (p.y - r.top()) as i32),
                    None => (-1, -1),
                };
                stay &= self.preview.interact(x, y, Pointer::Move);
                if pressed {
                    stay &= self.preview.interact(x, y, Pointer::Press)
                }
                if released {
                    stay &= self.preview.interact(x, y, Pointer::Release)
                }
                self.picture.set(ctx, w, h, self.preview.frame(time - self.start), TextureOptions::LINEAR);
                self.picture.paint(ui.painter(), r, Color32::WHITE)
            });
            let close = ui.vertical_centered(|ui| ui.button(tr!("Close")).clicked()).inner;
            !stay || close
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(40));
        r.inner || r.escape
    }
}
