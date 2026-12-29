//! Éléments communs : services partagés, dialogues, tableaux, champs.

use crate::settings::{Folders, Settings};
use eframe::egui::*;
use rustine_core::binary::{Pattern, hex, parse_hex};
use rustine_core::{Bytes, paths, payload};
use std::collections::{BTreeSet, VecDeque};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};

pub const TARGET_HELP: &str = "Examples for target filenames:\n  targetfile.exe\n  subfolder/targetfile.exe\n  %windir%\\system32\\targetfile.exe\n  %HOME%/.config/app.conf   (Linux)\n  *.exe or *   (the user selects the file)\n  %rustine_last_path%/myfile.exe\n  %rustine_last_file%";

/// Ce que tous les dialogues partagent.
pub struct Cx {
    pub settings: Settings,
    pub folders: Folders,
    /// Fichiers déposés sur la fenêtre, pas encore pris par un champ.
    pub dropped: Vec<PathBuf>,
    alerts: VecDeque<String>,
    pickers: Arc<AtomicUsize>,
    /// Tests : réponses des sélecteurs de fichiers.
    pub scripted: Option<VecDeque<Vec<PathBuf>>>,
}
impl Cx {
    pub fn new(folders: Folders) -> Self {
        let settings = Settings::load(&folders.settings());
        Self { settings, folders, dropped: vec![], alerts: VecDeque::new(), pickers: Arc::default(), scripted: None }
    }
    /// Message à fermer avant de continuer ; vide : rien.
    pub fn alert(&mut self, text: impl Into<String>) {
        self.alerts.extend(Some(text.into()).filter(|t| !t.is_empty()))
    }
    pub fn show_alerts(&mut self, ctx: &Context) {
        if let Some(text) = self.alerts.front()
            && message(ctx, "alert", text, &["OK"]).is_some()
        {
            self.alerts.pop_front();
        }
    }
    pub fn alerting(&self) -> bool {
        !self.alerts.is_empty()
    }
    /// Un sélecteur de fichiers du système est ouvert.
    pub fn picking(&self) -> bool {
        self.pickers.load(Ordering::Relaxed) > 0
    }
    /// Le fichier, ou un message.
    pub fn load(&mut self, path: impl AsRef<Path>) -> Option<Bytes> {
        let path = path.as_ref();
        if path.as_os_str().is_empty() {
            self.alert(tr!("Please select a file!"));
            return None;
        }
        let data = payload::read_file(path);
        if data.is_none() {
            self.alert(format!("{}{}", tr!("Can't access file!\n"), path.display()))
        }
        data
    }
}

/// Texte traduit d'un bouton, sans le « & » des raccourcis de Qt.
pub fn label(english: &str) -> String {
    tr!(english).replace('&', "")
}

// ---------------------------------------------------------------- dialogues

pub struct Shown<R> {
    pub inner: R,
    /// Échap : fermer.
    pub escape: bool,
    /// Entrée, hors d'un champ : accepter.
    pub enter: bool,
}

/// Fenêtre au premier plan.
pub fn modal<R>(ctx: &Context, id: Id, title: &str, width: f32, content: impl FnOnce(&mut Ui) -> R) -> Shown<R> {
    let r = Modal::new(id).show(ctx, |ui| {
        ui.set_width(width.min(ctx.content_rect().width() - 60.0));
        ui.vertical_centered(|ui| ui.strong(title));
        ui.separator();
        content(ui)
    });
    let alone = r.is_top_modal && !r.any_popup_open;
    let escape = alone && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    let free = alone && !ctx.text_edit_focused() && ctx.memory(|m| m.focused().is_none());
    let enter = free && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
    Shown { inner: r.inner, escape, enter }
}

/// Boîte de message. Entrée : le premier bouton ; Échap : le dernier.
pub fn message(ctx: &Context, id: &str, text: &str, buttons: &[&str]) -> Option<usize> {
    let enter = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
    let shown = modal(ctx, Id::unique(("message", id)), "Rustine", 460.0, |ui| {
        let most = ctx.content_rect().height() - 180.0;
        ScrollArea::vertical().max_height(most).show(ui, |ui| ui.add(Label::new(text).wrap()));
        ui.add_space(8.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut clicked = None;
            for (i, b) in buttons.iter().enumerate().rev() {
                if ui.add(Button::new(tr!(b)).min_size(vec2(70.0, 0.0))).clicked() {
                    clicked = Some(i)
                }
            }
            clicked
        })
        .inner
    });
    shown.inner.or(enter.then_some(0)).or(shown.escape.then(|| buttons.len() - 1))
}

pub enum Check<T> {
    Done(T),
    /// Reste ouvert, avec ce message.
    Bad(String),
    /// Demande une confirmation.
    Ask(String, T),
}
pub fn bad<T>(english: &str) -> Check<T> {
    Check::Bad(tr!(english).into())
}

/// Contenu d'un dialogue qui produit un `T`.
pub trait Form<T> {
    fn title(&self) -> String;
    fn width(&self) -> f32 {
        560.0
    }
    fn save_label(&self) -> &'static str {
        "&Save"
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx);
    /// Vrai pour accepter sans passer par le bouton.
    fn accepted(&self) -> bool {
        false
    }
    fn check(&mut self, cx: &mut Cx) -> Check<T>;
}

pub struct Dialog<T> {
    id: Id,
    form: Box<dyn Form<T>>,
    question: Option<(String, T)>,
}
impl<T> Dialog<T> {
    pub fn new(form: impl Form<T> + 'static) -> Self {
        Self::boxed(Box::new(form))
    }
    pub fn boxed(form: Box<dyn Form<T>>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self { id: Id::unique(("dialog", NEXT.fetch_add(1, Ordering::Relaxed))), form, question: None }
    }
    /// `None` : toujours ouvert ; `Some(None)` : annulé.
    pub fn show(&mut self, ctx: &Context, cx: &mut Cx) -> Option<Option<T>> {
        let form = &mut self.form;
        let shown = modal(ctx, self.id, &form.title(), form.width(), |ui| {
            let most = ctx.content_rect().height() - 130.0;
            ScrollArea::vertical().max_height(most).show(ui, |ui| form.ui(ui, cx));
            ui.add_space(4.0);
            ui.separator();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let save = ui.add(Button::new(label(form.save_label())).min_size(vec2(80.0, 0.0))).clicked();
                (save, ui.button(label("&Cancel")).clicked())
            })
            .inner
        });
        let (save, cancel) = shown.inner;
        if save || shown.enter || self.form.accepted() {
            match self.form.check(cx) {
                Check::Done(t) => return Some(Some(t)),
                Check::Bad(text) => cx.alert(text),
                Check::Ask(text, t) => self.question = Some((text, t)),
            }
        } else if cancel || shown.escape {
            return Some(None);
        }
        let answer = self.question.as_ref().and_then(|(text, _)| message(ctx, "question", text, &["Yes", "No"]));
        match answer {
            Some(0) => Some(self.question.take().map(|q| q.1)),
            Some(_) => {
                self.question = None;
                None
            }
            None => None,
        }
    }
}

/// Affiche le dialogue enfant s'il y en a un ; donne son résultat une seule fois.
pub fn child<T>(slot: &mut Option<Dialog<T>>, ctx: &Context, cx: &mut Cx) -> Option<T> {
    let result = slot.as_mut()?.show(ctx, cx)?;
    *slot = None;
    result
}

// ---------------------------------------------------------------- sélecteurs de fichiers

pub enum Want {
    File,
    Files,
    Folder,
    /// Avec un nom proposé.
    Save(String),
}

/// Sélecteur du système, dans son propre fil : la fenêtre continue de se dessiner.
#[derive(Default)]
pub struct Picker(Option<(Receiver<Vec<PathBuf>>, String)>);

/// « Images (*.png *.jpg);;All files (*) »
fn filters(text: &str) -> Vec<(String, Vec<String>)> {
    let one = |f: &str| {
        let (name, kinds) = f.rsplit_once(" (")?;
        let kinds = kinds.trim_end_matches(')').split(' ').map(|k| k.trim_start_matches("*.").into());
        Some((name.into(), kinds.collect()))
    };
    text.split(";;").filter_map(one).collect()
}

impl Picker {
    /// `key` : usage, dont le dernier dossier est retenu.
    pub fn open(&mut self, ctx: &Context, cx: &mut Cx, want: Want, title: &str, key: &str, kinds: &str) {
        let (send, receive) = channel();
        self.0 = Some((receive, key.into()));
        if let Some(answers) = &mut cx.scripted {
            let _ = send.send(answers.pop_front().unwrap_or_default());
            return;
        }
        let mut dialog = rfd::FileDialog::new().set_title(label(title));
        for (name, kinds) in filters(kinds) {
            dialog = dialog.add_filter(name, &kinds)
        }
        if let Some(d) = cx.settings.dir(key) {
            dialog = dialog.set_directory(d)
        }
        let (ctx, open) = (ctx.clone(), cx.pickers.clone());
        open.fetch_add(1, Ordering::Relaxed);
        std::thread::spawn(move || {
            let found = match want {
                Want::File => dialog.pick_file().into_iter().collect(),
                Want::Files => dialog.pick_files().unwrap_or_default(),
                Want::Folder => dialog.pick_folder().into_iter().collect(),
                Want::Save(name) => dialog.set_file_name(name).save_file().into_iter().collect(),
            };
            open.fetch_sub(1, Ordering::Relaxed);
            let _ = send.send(found);
            ctx.request_repaint()
        });
    }
    /// Pas encore de réponse.
    pub fn waiting(&self) -> bool {
        self.0.is_some()
    }
    /// Les fichiers choisis, une seule fois.
    pub fn poll(&mut self, cx: &mut Cx) -> Option<Vec<PathBuf>> {
        let found = self.0.as_ref()?.0.try_recv().ok()?;
        let (_, key) = self.0.take()?;
        cx.settings.remember_dir(&key, found.first()?);
        Some(found)
    }
    pub fn poll_one(&mut self, cx: &mut Cx) -> Option<PathBuf> {
        self.poll(cx)?.into_iter().next()
    }
}

// ---------------------------------------------------------------- champs

/// Une ligne « nom : champ ».
pub fn row(ui: &mut Ui, name: &str, content: impl FnOnce(&mut Ui) -> Response) -> Response {
    ui.horizontal(|ui| {
        let width = 160.0_f32.min(ui.available_width() * 0.4);
        let r = ui.allocate_ui_with_layout(vec2(width, 20.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_width(width);
            ui.add(Label::new(tr!(name)).wrap())
        });
        content(ui).labelled_by(r.inner.id)
    })
    .inner
}
pub fn group<R>(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(3.0);
    Frame::group(ui.style())
        .show(ui, |ui| {
            ui.take_available_width();
            ui.label(RichText::new(tr!(title)).small().strong());
            // Pour les lecteurs d'écran : un champ sans nom prend celui du groupe.
            ui.name_inputs(tr!(title), content)
        })
        .inner
}
/// Remarque en petits caractères.
pub fn note(ui: &mut Ui, english: &str) {
    ui.add(Label::new(RichText::new(tr!(english)).weak()).wrap());
}
pub fn check(ui: &mut Ui, on: &mut bool, english: &str) -> Response {
    ui.checkbox(on, label(english))
}
/// Champ de texte, avec son menu du clic droit.
pub fn field(ui: &mut Ui, edit: TextEdit) -> Response {
    let r = ui.add(edit);
    edit_menu(ui, &r, true);
    r
}
/// Champ en lecture seule : son menu ne fait que copier.
pub fn read_only(ui: &mut Ui, edit: TextEdit) -> Response {
    let r = ui.add(edit);
    edit_menu(ui, &r, false);
    r
}
/// Couper, copier, coller, tout sélectionner.
fn edit_menu(ui: &Ui, r: &Response, editable: bool) {
    let ctx = ui.ctx();
    let load = || text_edit::TextEditState::load(ctx, r.id).unwrap_or_default();
    let select = |range| {
        let mut state = load();
        state.cursor.set_char_range(Some(range));
        state.store(ctx, r.id)
    };
    // egui remplace la sélection à chaque appui, même du bouton droit, et l'oublie quand le champ perd le clavier,
    // ce que fait un clic dans le menu : celle d'avant est remise.
    let kept = r.id.with("selection");
    let right = ui.input(|i| {
        let p = &i.pointer;
        p.secondary_pressed() || p.secondary_down() || p.secondary_released()
    });
    let left = r.context_menu_opened() && ctx.memory(|m| m.focused().is_none());
    if !right && !left {
        let range = load().cursor.char_range().filter(|c| r.has_focus() && !c.is_empty());
        ctx.data_mut(|d| d.insert_temp(kept, range));
    } else if let Some(range) = ctx.data(|d| d.get_temp::<Option<text::CCursorRange>>(kept)).flatten() {
        select(range)
    }
    if left || r.secondary_clicked() {
        r.request_focus()
    }
    r.context_menu(|ui| {
        let selected = load().cursor.char_range().is_some_and(|c| !c.is_empty());
        let item = |ui: &mut Ui, on, name, keys| ui.add_enabled(on, Button::new(name).shortcut_text(keys)).clicked();
        if editable && item(ui, selected, tr!("Cut"), "Ctrl+X") {
            ctx.send_viewport_cmd(ViewportCommand::RequestCut)
        }
        if item(ui, selected, tr!("Copy"), "Ctrl+C") {
            ctx.send_viewport_cmd(ViewportCommand::RequestCopy)
        }
        if editable && item(ui, true, tr!("Paste"), "Ctrl+V") {
            ctx.send_viewport_cmd(ViewportCommand::RequestPaste)
        }
        ui.separator();
        if item(ui, true, tr!("Select All"), "Ctrl+A") {
            // egui ramène la fin à celle du texte
            select(text::CCursorRange::two(text::CCursor::new(0), text::CCursor::new(usize::MAX)))
        }
    });
}
pub fn text(ui: &mut Ui, s: &mut String) -> Response {
    field(ui, TextEdit::singleline(s).desired_width(f32::INFINITY))
}
pub fn hinted(ui: &mut Ui, s: &mut String, hint: &str) -> Response {
    field(ui, TextEdit::singleline(s).desired_width(f32::INFINITY).hint_text(hint.to_string()))
}
pub fn area(ui: &mut Ui, s: &mut String, rows: usize) -> Response {
    let edit = TextEdit::multiline(s).font(TextStyle::Monospace).desired_width(f32::INFINITY).desired_rows(rows);
    ScrollArea::vertical().id_salt(ui.next_auto_id()).max_height(rows as f32 * 16.0 + 12.0).show(ui, |ui| field(ui, edit)).inner
}
/// Nombre : à glisser ou à taper.
pub fn spin(ui: &mut Ui, v: &mut u32, range: RangeInclusive<u32>, suffix: &str) -> Response {
    ui.add(DragValue::new(v).range(range).suffix(suffix.to_string()).update_while_editing(false))
}
pub fn choice<T: Copy + PartialEq>(ui: &mut Ui, id: &str, value: &mut T, items: &[(T, &str)]) -> Response {
    let shown = items.iter().find(|i| i.0 == *value).map_or("", |i| i.1);
    let before = *value;
    let mut r = ComboBox::from_id_salt(id).selected_text(tr!(shown)).width(180.0).show_ui(ui, |ui| {
        for (v, name) in items {
            ui.selectable_value(value, *v, tr!(name));
        }
    });
    if *value != before {
        r.response.mark_changed()
    }
    r.response
}
/// Texte libre, avec des propositions.
pub fn suggested(ui: &mut Ui, s: &mut String, items: &[String]) -> Response {
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 34.0).max(60.0);
        let r = field(ui, TextEdit::singleline(s).desired_width(width));
        ui.add_enabled_ui(!items.is_empty(), |ui| {
            ui.menu_button("⏷", |ui| {
                for i in items {
                    if ui.button(i).clicked() {
                        *s = i.clone()
                    }
                }
            })
        });
        r
    })
    .inner
}

/// Nombre hexadécimal en cours de saisie.
#[derive(Clone, Default)]
pub struct HexField(pub String);
impl HexField {
    /// Vide pour zéro.
    pub fn new(v: u64) -> Self {
        if v == 0 { Self::default() } else { Self::always(v) }
    }
    pub fn always(v: u64) -> Self {
        Self(hex(v))
    }
    pub fn byte(v: u8) -> Self {
        Self(format!("{v:02X}"))
    }
    pub fn filled(&self) -> bool {
        !self.0.trim().is_empty()
    }
    pub fn value(&self) -> u64 {
        parse_hex(&self.0).unwrap_or(0)
    }
    pub fn ui(&mut self, ui: &mut Ui) -> Response {
        let before = self.0.clone();
        let r = field(ui, TextEdit::singleline(&mut self.0).font(TextStyle::Monospace).desired_width(130.0));
        if !self.0.trim().is_empty() && !["0x", "0X"].contains(&self.0.trim()) && parse_hex(&self.0).is_none() {
            self.0 = before // comme un filtre de saisie
        }
        r
    }
}

/// Motif hexadécimal, avec sa longueur (« ? » : invalide).
#[derive(Clone, Default)]
pub struct PatternField(pub String);
impl PatternField {
    pub fn pattern(&self) -> Option<Pattern> {
        Pattern::parse(&self.0)
    }
    pub fn ui(&mut self, ui: &mut Ui) -> Response {
        ui.horizontal(|ui| {
            let p = self.pattern();
            let width = (ui.available_width() - 48.0).max(60.0);
            let edit = TextEdit::singleline(&mut self.0).font(TextStyle::Monospace).desired_width(width).hint_text("AB ?? EF 01 ?? 03");
            let mut r = field(ui, edit);
            let count = match &p {
                Some(p) => p.len().to_string(),
                None if self.0.trim().is_empty() => "0".into(),
                None => "?".into(),
            };
            ui.label(count).on_hover_text(tr!("shows the pattern length - '?' means invalid pattern format"));
            if let Some(p) = p {
                if r.lost_focus() {
                    self.0 = p.to_string()
                }
                let shown = |b: &Option<u8>| b.filter(|b| (32..127).contains(b)).map_or('.', char::from);
                r = r.on_hover_text(p.0.iter().take(200).map(shown).collect::<String>())
            }
            r
        })
        .inner
    }
}

/// Champ de fichier : bouton « ... » et glisser-déposer.
#[derive(Default)]
pub struct FileField {
    pub text: String,
    /// Chemin entier du dernier fichier choisi.
    pub last: Option<PathBuf>,
    /// Ne garde que le nom : cible d'un patch.
    name_only: bool,
    picker: Picker,
}
impl FileField {
    pub fn name(text: &str) -> Self {
        Self { text: text.into(), name_only: true, ..Default::default() }
    }
    pub fn path(text: &str) -> Self {
        Self { text: text.into(), ..Default::default() }
    }
    pub fn value(&self) -> String {
        self.text.trim().into()
    }
    /// Le fichier qui vient d'être choisi.
    pub fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) -> (Response, Option<PathBuf>) {
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 38.0).max(60.0);
            let hint = if self.name_only { "" } else { tr!("drag and drop your file here") };
            let mut r = field(ui, TextEdit::singleline(&mut self.text).desired_width(width).hint_text(hint));
            if self.name_only {
                r = r.on_hover_text(tr!(TARGET_HELP))
            }
            if ui.button("...").on_hover_text(tr!("Open")).clicked() {
                self.picker.open(ui.ctx(), cx, Want::File, "Open", "files", "")
            }
            let mut found = self.picker.poll_one(cx);
            // Le système ne dit pas toujours où le fichier est déposé : à défaut, le premier champ vide le prend.
            if !cx.dropped.is_empty() && ui.is_enabled() && (r.contains_pointer() || self.text.is_empty()) {
                found = Some(cx.dropped.remove(0));
                cx.settings.remember_dir("files", found.as_ref().unwrap())
            }
            if let Some(p) = &found {
                self.text = if self.name_only { paths::file_name(p) } else { paths::text(p) };
                self.last = Some(p.clone())
            }
            (r, found)
        })
        .inner
    }
}

// ---------------------------------------------------------------- tableaux

#[derive(Default)]
pub struct Selection {
    pub rows: BTreeSet<usize>,
    pub current: Option<usize>,
    scroll: bool,
}
impl Selection {
    pub fn set(&mut self, row: Option<usize>) {
        self.rows = row.into_iter().collect();
        self.current = row;
        self.scroll = true
    }
}

#[derive(Default)]
pub struct TableEvents {
    pub open: Option<usize>,
    pub delete: bool,
    pub changed: bool,
}

/// Tableau à lignes d'une seule hauteur : seules celles qui se voient sont dessinées.
/// `columns` : titre et part de la largeur.
#[allow(clippy::too_many_arguments)]
pub fn table(
    ui: &mut Ui,
    id: &str,
    columns: &[(&str, f32)],
    count: usize,
    selection: &mut Selection,
    multiple: bool,
    height: f32,
    mut cell: impl FnMut(usize, usize) -> String,
) -> TableEvents {
    const ROW: f32 = 20.0;
    let mut events = TableEvents::default();
    let id = ui.make_persistent_id(id);
    let total: f32 = columns.iter().map(|c| c.1).sum();
    let places = |r: Rect| {
        let mut x = r.left();
        let cut = move |c: &(&str, f32)| {
            let w = r.width() * c.1 / total;
            x += w;
            Rect::from_min_size(pos2(x - w + 4.0, r.top()), vec2(w - 6.0, r.height()))
        };
        columns.iter().map(cut).collect::<Vec<_>>()
    };
    let put = |ui: &Ui, r: Rect, text: &str, font: TextStyle, color: Color32| {
        let mut job = text::LayoutJob::simple_singleline(text.into(), font.resolve(ui.style()), color);
        job.wrap = text::TextWrapping::truncate_at_width(r.width());
        let galley = ui.painter().layout_job(job);
        let at = pos2(r.left(), r.center().y - galley.size().y / 2.0);
        ui.painter().with_clip_rect(r.intersect(ui.clip_rect())).galley(at, galley, color)
    };
    Frame::new().fill(ui.visuals().extreme_bg_color).stroke(ui.visuals().widgets.noninteractive.bg_stroke).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let width = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(width, ROW), Sense::hover());
        ui.painter().rect_filled(r, 0.0, ui.visuals().faint_bg_color);
        for (place, c) in places(r).into_iter().zip(columns) {
            put(ui, place, tr!(c.0), TextStyle::Small, ui.visuals().strong_text_color())
        }
        let mut area = ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).max_height(height).min_scrolled_height(height);
        if let Some(c) = selection.current.filter(|_| std::mem::take(&mut selection.scroll)) {
            let state = scroll_area::State::load(ui.ctx(), ui.make_persistent_id(id)).unwrap_or_default();
            let (top, low) = (state.unclamped_offset().y, state.unclamped_offset().y + height - ROW);
            let y = c as f32 * ROW;
            if y < top || y > low {
                area = area.vertical_scroll_offset((y - height / 2.0).max(0.0))
            }
        }
        area.show_rows(ui, ROW, count, |ui, rows| {
            for i in rows {
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
                let response = ui.interact(r, id.with(i), Sense::click());
                let cells: Vec<String> = (0..columns.len()).map(|c| cell(i, c)).collect();
                let on = selection.rows.contains(&i);
                response.widget_info(|| WidgetInfo::selected(Role::Row, true, on, cells.join(" ")));
                let color = if on {
                    ui.painter().rect_filled(r, 0.0, ui.visuals().selection.bg_fill);
                    ui.visuals().strong_text_color()
                } else {
                    if i % 2 == 1 {
                        ui.painter().rect_filled(r, 0.0, ui.visuals().faint_bg_color);
                    }
                    ui.visuals().text_color()
                };
                for (place, text) in places(r).into_iter().zip(&cells) {
                    put(ui, place, text, TextStyle::Monospace, color)
                }
                if response.clicked() {
                    ui.memory_mut(|m| m.request_focus(id));
                    let keys = ui.input(|i| i.modifiers);
                    match selection.current {
                        Some(from) if multiple && keys.shift => selection.rows = (from.min(i)..=from.max(i)).collect(),
                        _ if multiple && keys.command => {
                            if !selection.rows.remove(&i) {
                                selection.rows.insert(i);
                            }
                            selection.current = Some(i)
                        }
                        _ => (selection.rows, selection.current) = ([i].into(), Some(i)),
                    }
                    events.changed = true
                }
                if response.double_clicked() {
                    events.open = Some(i)
                }
                if response.hovered() && cells.iter().any(|c| c.len() > 24) {
                    response.on_hover_text(cells.join("\n"));
                }
            }
        });
    });
    ui.interact(Rect::NOTHING, id, Sense::focusable_noninteractive());
    if ui.memory(|m| m.has_focus(id)) {
        ui.memory_mut(|m| m.set_focus_lock_filter(id, EventFilter { vertical_arrows: true, ..Default::default() }));
        let key = |k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let step = key(Key::ArrowDown) as isize - key(Key::ArrowUp) as isize;
        if step != 0 && count > 0 {
            let to = selection.current.map_or(0, |c| c.saturating_add_signed(step).min(count - 1));
            selection.set(Some(to));
            events.changed = true
        }
        events.delete = key(Key::Delete);
        if key(Key::Enter) {
            events.open = selection.current
        }
    }
    events
}

type CellText<E> = Box<dyn Fn(&E, usize) -> String>;
type Editor<E> = Box<dyn Fn(&E) -> Box<dyn Form<E>>>;

/// Tableau avec Ajouter / Modifier / Enlever / Vider / Monter / Descendre.
pub struct ListEditor<E> {
    pub rows: Vec<E>,
    pub selection: Selection,
    columns: Vec<(&'static str, f32)>,
    text: CellText<E>,
    editor: Editor<E>,
    fresh: E,
    open: Option<(Option<usize>, Dialog<E>)>,
}
impl<E: Clone + 'static> ListEditor<E> {
    pub fn new(
        rows: Vec<E>,
        fresh: E,
        columns: Vec<(&'static str, f32)>,
        text: impl Fn(&E, usize) -> String + 'static,
        editor: impl Fn(&E) -> Box<dyn Form<E>> + 'static,
    ) -> Self {
        let mut selection = Selection::default();
        selection.set((!rows.is_empty()).then_some(0));
        Self { rows, selection, columns, text: Box::new(text), editor: Box::new(editor), fresh, open: None }
    }
    pub fn append(&mut self, more: Vec<E>) {
        self.rows.extend(more);
        self.selection.set(self.rows.len().checked_sub(1))
    }
    fn edit(&mut self, i: Option<usize>, cx: &mut Cx) {
        match i.and_then(|i| self.rows.get(i)) {
            Some(e) => self.open = Some((i, Dialog::boxed((self.editor)(e)))),
            None => cx.alert(tr!("Select an item from table!")),
        }
    }
    pub fn ui(&mut self, ui: &mut Ui, cx: &mut Cx, height: f32) {
        let current = self.selection.current.filter(|&i| i < self.rows.len());
        let mut remove = false;
        ui.horizontal(|ui| {
            let mut button = |t| ui.button(label(t)).clicked();
            if button("&Add") {
                self.open = Some((None, Dialog::boxed((self.editor)(&self.fresh))))
            }
            if button("&Edit") {
                self.edit(current, cx)
            }
            remove = button("&Remove");
            if button("Clear &List") {
                self.rows.clear();
                self.selection.set(None)
            }
            for (name, up) in [("&Up", true), ("&Down", false)] {
                if button(name)
                    && let Some(i) = current
                {
                    let to = if up { i.checked_sub(1) } else { Some(i + 1).filter(|&t| t < self.rows.len()) };
                    if let Some(to) = to {
                        self.rows.swap(i, to);
                        self.selection.set(Some(to))
                    }
                }
            }
        });
        let (rows, text) = (&self.rows, &self.text);
        let e = table(ui, "list", &self.columns, rows.len(), &mut self.selection, false, height, |r, c| text(&rows[r], c));
        if e.open.is_some() {
            self.edit(e.open, cx)
        }
        if let Some(i) = current.filter(|&i| (remove || e.delete) && i < self.rows.len()) {
            self.rows.remove(i);
            self.selection.set(self.rows.len().checked_sub(1).map(|last| i.min(last)))
        }
        if let Some((at, dialog)) = &mut self.open
            && let Some(result) = dialog.show(ui.ctx(), cx)
        {
            match (result, *at) {
                (Some(e), Some(i)) => self.rows[i] = e,
                (Some(e), None) => self.append(vec![e]),
                _ => {}
            }
            self.open = None
        }
    }
}

// ---------------------------------------------------------------- images

/// Image affichée, dont les pixels peuvent changer.
#[derive(Default)]
pub struct Picture {
    texture: Option<TextureHandle>,
}
impl Picture {
    /// Pixels 0xRRGGBB, opaques.
    pub fn set(&mut self, ctx: &Context, w: i32, h: i32, px: &[u32], options: TextureOptions) {
        let color = |c: &u32| {
            let [b, g, r, _] = c.to_le_bytes();
            Color32::from_rgb(r, g, b)
        };
        self.put(ctx, ColorImage::new([w as usize, h as usize], px.iter().map(color).collect()), options)
    }
    pub fn put(&mut self, ctx: &Context, image: ColorImage, options: TextureOptions) {
        match &mut self.texture {
            Some(t) if t.resolution() == image.resolution() => t.set(image, options),
            t => *t = Some(ctx.load_texture("image", image, options)),
        }
    }
    pub fn paint(&self, p: &Painter, r: Rect, tint: Color32) {
        if let Some(t) = &self.texture {
            p.image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
        }
    }
    /// Dans cette place, sans la déformer.
    pub fn show(&self, ui: &mut Ui, size: Vec2) -> Response {
        let (r, response) = ui.allocate_exact_size(size, Sense::hover());
        if let Some(t) = &self.texture {
            let s = t.resolution_vec2();
            self.paint(ui.painter(), Rect::from_center_size(r.center(), s * (size / s).min_elem().min(1.0)), Color32::WHITE)
        }
        response
    }
}
pub fn color_image(i: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw())
}

/// Texte d'un bouton qui laisse de la place à une image, à gauche.
pub fn indented(text: &str, by: f32) -> text::LayoutJob {
    let mut job = text::LayoutJob::default();
    job.append(text, by, TextFormat { font_id: FontId::proportional(13.0), color: Color32::PLACEHOLDER, ..Default::default() });
    job
}

pub fn color32(c: u32) -> Color32 {
    let [b, g, r, _] = c.to_le_bytes();
    Color32::from_rgb(r, g, b)
}
fn packed(c: Color32) -> u32 {
    u32::from(c.r()) << 16 | u32::from(c.g()) << 8 | u32::from(c.b())
}

/// Bouton de couleur : palette et code hexadécimal. Avec `auto`, un clic droit remet la couleur automatique.
pub fn color_button(ui: &mut Ui, name: &str, c: &mut u32, auto: Option<u32>) -> Response {
    let automatic = *c > 0xFF_FFFF;
    let text = match auto {
        Some(_) if automatic => indented("Auto", 0.0),
        Some(_) => indented("", 0.0),
        None => indented(name, 22.0),
    };
    let mut r = ui.add(Button::new(text).min_size(vec2(if auto.is_some() { 54.0 } else { ui.available_width() }, 24.0)));
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    if !automatic {
        let at = Rect::from_min_size(
            r.rect.min + vec2(5.0, 4.0),
            vec2(if auto.is_some() { r.rect.width() - 10.0 } else { 18.0 }, r.rect.height() - 8.0),
        );
        ui.painter().rect(at, 2.0, color32(*c), Stroke::new(1.0, Color32::from_gray(120)), StrokeKind::Inside);
    }
    let before = *c;
    Popup::menu(&r).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.spacing_mut().slider_width = 220.0;
        let mut v = color32(auto.filter(|_| automatic).unwrap_or(*c));
        if color_picker::color_picker_color32(ui, &mut v, color_picker::Alpha::Opaque) {
            *c = packed(v)
        }
        let id = ui.scope_id().with("hex");
        let now = format!("#{:06X}", packed(v));
        let mut typed = ui.data(|d| d.get_temp::<String>(id)).unwrap_or(now.clone());
        let edit = ui.add(TextEdit::singleline(&mut typed).font(TextStyle::Monospace).desired_width(90.0));
        let code = typed.trim().trim_start_matches('#');
        if edit.changed()
            && code.len() == 6
            && let Ok(v) = u32::from_str_radix(code, 16)
        {
            *c = v
        }
        // has_focus() consulte le contexte egui, déjà verrouillé dans data_mut.
        let focused = edit.has_focus();
        ui.data_mut(|d| {
            if focused {
                d.insert_temp(id, typed);
            } else {
                d.remove::<String>(id)
            }
        })
    });
    if auto.is_some() {
        if r.secondary_clicked() {
            *c = rustine_core::skin::AUTO
        }
        r = r.on_hover_text(tr!("Right-click to restore automatic color."));
    }
    if *c != before {
        r.mark_changed()
    }
    r
}

/// Demande un nom.
pub struct NameForm {
    pub title: &'static str,
    pub text: String,
}
impl Form<String> for NameForm {
    fn title(&self) -> String {
        tr!(self.title).into()
    }
    fn width(&self) -> f32 {
        360.0
    }
    fn save_label(&self) -> &'static str {
        "&OK"
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        row(ui, "Name", |ui| text(ui, &mut self.text));
    }
    fn check(&mut self, _: &mut Cx) -> Check<String> {
        Check::Done(self.text.trim().into())
    }
}

/// Texte sur une ligne.
pub fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
