//! Formulaires des modules Offset et Search & Replace, et leurs outils.

use super::kit::*;
use crate::compare::{Rules, generate_patterns};
use eframe::egui::*;
use rustine_core::binary::{Image, *};
use rustine_core::model::*;
use rustine_core::paths;
use std::path::Path;

const USED_TIP: &str = "when a file is used by the system\nthe patcher will try to patch it anyway...";
const CHECKSUM_TIP: &str =
    "Fixes the CheckSum in IMAGE_OPTIONAL_HEADER after patching.\nNeeded for drivers and for DLLs loaded at boot time.";
const NO_TARGET: &str = "You have not entered a target filename!\nKeep the module like this?";

fn file_options(ui: &mut Ui, used: &mut bool, time: &mut bool, checksum: &mut bool) {
    check(ui, used, "Try patching &used file").on_hover_text(tr!(USED_TIP));
    check(ui, time, "Keep original file time");
    check(ui, checksum, "Fix PE CheckSum").on_hover_text(tr!(CHECKSUM_TIP));
}
/// Sans cible, demande confirmation.
fn with_target(target: &str, m: Module) -> Check<Module> {
    if target.is_empty() { Check::Ask(tr!(NO_TARGET).into(), m) } else { Check::Done(m) }
}

// ---------------------------------------------------------------- Offset

pub struct OffsetForm {
    m: OffsetPatch,
    file: FileField,
    original: FileField,
    patched: FileField,
    old_size: HexField,
    new_size: HexField,
    crc: HexField,
    offset: HexField,
    old_byte: HexField,
    new_byte: HexField,
    selection: Selection,
    import: Option<Dialog<Vec<OffsetEntry>>>,
}
impl OffsetForm {
    pub fn new(m: OffsetPatch) -> Self {
        let crc = if m.check_crc { HexField::always(m.crc.into()) } else { HexField::new(m.crc.into()) };
        Self {
            file: FileField::name(&m.target),
            original: FileField::path(""),
            patched: FileField::path(""),
            old_size: HexField::new(m.old_size),
            new_size: HexField::new(m.new_size),
            crc,
            offset: HexField::default(),
            old_byte: HexField::default(),
            new_byte: HexField::default(),
            selection: Selection::default(),
            import: None,
            m,
        }
    }
    fn put(&mut self, add: bool, cx: &mut Cx) {
        if !self.offset.filled() || !self.old_byte.filled() || !self.new_byte.filled() {
            return cx.alert(tr!("Please fill all fields with data!"));
        }
        let (Ok(old_byte), Ok(new_byte)) = (u8::try_from(self.old_byte.value()), u8::try_from(self.new_byte.value())) else {
            return cx.alert(tr!("Enter one byte (00 - FF). Use 'Import Hexpattern' for more."));
        };
        let e = OffsetEntry { offset: self.offset.value(), old_byte, new_byte };
        if add {
            self.m.entries.push(e);
            self.selection.set(Some(self.m.entries.len() - 1))
        } else if let Some(at) = self.selection.current.and_then(|i| self.m.entries.get_mut(i)) {
            *at = e
        } else {
            cx.alert(tr!("Select an item from table!"))
        }
    }
    fn compare(&mut self, cx: &mut Cx) {
        let Some(a) = cx.load(self.original.value()) else { return };
        let Some(b) = cx.load(self.patched.value()) else { return };
        if self.m.mode != AddrMode::File && Image::parse(&b).is_none() {
            return cx.alert(tr!("Not a PE or ELF file: use the File Offset mode."));
        }
        let (rows, skipped) = compare_files(&a, &b, self.m.mode);
        if rows.len() > 2_000_000 {
            return cx.alert(tr!("These files are too different."));
        }
        if rows.is_empty() && skipped == 0 && a.len() == b.len() {
            return cx.alert(tr!("The files are identical."));
        }
        self.m.entries = rows;
        self.selection.set(None);
        self.old_size = HexField::always(a.len() as u64);
        self.new_size = HexField::new(if a.len() == b.len() { 0 } else { b.len() as u64 });
        self.crc = HexField::always(crc32(&a).into());
        if self.file.value().is_empty() {
            self.file.text = paths::file_name(Path::new(&self.original.value()))
        }
        if skipped > 0 {
            cx.alert(tr!("%1 difference(s) have no address in this mode and were skipped.\nUse the File Offset mode.", skipped))
        }
    }
}
impl Form<Module> for OffsetForm {
    fn title(&self) -> String {
        tr!("Offset Patchdata").into()
    }
    fn width(&self) -> f32 {
        800.0
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        group(ui, "Target File", |ui| {
            row(ui, "File:", |ui| self.file.ui(ui, cx).0);
            ui.columns(2, |ui| {
                let m = &mut self.m;
                let u = &mut ui[0];
                row(u, "Old Filesize", |ui| self.old_size.ui(ui))
                    .on_hover_text(tr!("size of the original file (hexadecimal)\nleave blank to skip the filesize check"));
                row(u, "New Filesize", |ui| self.new_size.ui(ui)).on_hover_text(tr!("leave blank to keep the original filesize"));
                row(u, "CRC32:", |ui| self.crc.ui(ui));
                check(u, &mut m.check_crc, "Enable CRC32 check");
                let u = &mut ui[1];
                check(u, &mut m.skip_old_bytes, "Don't check original (old) bytes");
                file_options(u, &mut m.try_used, &mut m.keep_time, &mut m.fix_checksum)
            });
            ui.horizontal(|ui| {
                ui.label(tr!("Patchmode"));
                let modes = [
                    (AddrMode::File, "File Offset"),
                    (AddrMode::Va, "Virtual Address (VA)"),
                    (AddrMode::Rva, "Relative Virtual Address (RVA)"),
                ];
                for (mode, name) in modes {
                    ui.radio_value(&mut self.m.mode, mode, tr!(name))
                        .on_hover_text(tr!("Addresses of a PE or ELF file, converted to file offsets by the patcher."));
                }
            })
        });
        group(ui, "Compare Files", |ui| {
            row(ui, "Original File:", |ui| self.original.ui(ui, cx).0);
            row(ui, "Patched File:", |ui| self.patched.ui(ui, cx).0);
            if ui.button(label("Co&mpare")).clicked() {
                self.compare(cx)
            }
        });
        let title = match self.m.mode {
            AddrMode::File => "RAW Offset",
            AddrMode::Va => "VA",
            AddrMode::Rva => "RVA",
        };
        let mut remove = false;
        ui.horizontal_top(|ui| {
            let width = ui.available_width() - 230.0;
            let events = ui.vertical(|ui| {
                ui.set_width(width);
                let rows = &self.m.entries;
                let cell = |r: usize, c: usize| match c {
                    0 => hex(rows[r].offset),
                    1 => format!("{:02X}", rows[r].old_byte),
                    _ => format!("{:02X}", rows[r].new_byte),
                };
                let columns = [(title, 2.0), ("Old Byte", 1.0), ("New Byte", 1.0)];
                table(ui, "bytes", &columns, rows.len(), &mut self.selection, true, 250.0, cell)
            });
            remove = events.inner.delete;
            if events.inner.changed
                && let Some(e) = self.selection.current.and_then(|i| self.m.entries.get(i))
            {
                (self.offset, self.old_byte, self.new_byte) =
                    (HexField::always(e.offset), HexField::byte(e.old_byte), HexField::byte(e.new_byte))
            }
            ui.vertical(|ui| {
                group(ui, "Add and Edit", |ui| {
                    ui.label(tr!("Offset"));
                    self.offset.ui(ui);
                    ui.label(tr!("Original Byte"));
                    self.old_byte.ui(ui);
                    ui.label(tr!("Patched Byte"));
                    self.new_byte.ui(ui);
                    ui.horizontal(|ui| {
                        if ui.button(label("&Edit")).clicked() {
                            self.put(false, cx)
                        }
                        if ui.button(label("&Add")).clicked() {
                            self.put(true, cx)
                        }
                        remove |= ui.button(label("&Remove")).clicked()
                    });
                    if ui.button(label("Clear &List")).clicked() {
                        self.m.entries.clear();
                        self.selection.set(None)
                    }
                    if ui.button(tr!("Import Hexpattern")).clicked() {
                        self.import = Some(Dialog::new(HexImport { offset: HexField::always(0), ..Default::default() }))
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr!("Items"));
                    ui.strong(self.m.entries.len().to_string());
                    for (name, by) in [("&Up", -1), ("&Down", 1)] {
                        if ui.button(label(name)).clicked()
                            && let Some(i) = self.selection.current
                            && let Some(to) = i.checked_add_signed(by).filter(|&t| t < self.m.entries.len() && i < self.m.entries.len())
                        {
                            self.m.entries.swap(i, to);
                            self.selection.set(Some(to))
                        }
                    }
                })
            })
        });
        if remove && !self.selection.rows.is_empty() {
            let rows = std::mem::take(&mut self.selection.rows);
            let first = *rows.first().unwrap();
            let mut i = 0..;
            self.m.entries.retain(|_| !rows.contains(&i.next().unwrap()));
            self.selection.set(self.m.entries.len().checked_sub(1).map(|last| first.min(last)))
        }
        if let Some(more) = child(&mut self.import, ui.ctx(), cx) {
            self.m.entries.extend(more)
        }
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        if self.m.check_crc && !self.crc.filled() {
            return bad("Enter the CRC32 of the original file, or disable the check.");
        }
        let target = self.file.value();
        let m = OffsetPatch {
            target: target.clone(),
            old_size: self.old_size.value(),
            new_size: self.new_size.value(),
            crc: self.crc.value() as u32,
            ..self.m.clone()
        };
        with_target(&target, m.into())
    }
}

#[derive(Default)]
struct HexImport {
    old: PatternField,
    new: PatternField,
    offset: HexField,
}
impl Form<Vec<OffsetEntry>> for HexImport {
    fn title(&self) -> String {
        tr!("Import Hexpattern").into()
    }
    fn width(&self) -> f32 {
        640.0
    }
    fn save_label(&self) -> &'static str {
        "&Import"
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        row(ui, "Old Hexpattern", |ui| self.old.ui(ui));
        row(ui, "New Hexpattern", |ui| self.new.ui(ui));
        row(ui, "Offset", |ui| self.offset.ui(ui));
    }
    fn check(&mut self, _: &mut Cx) -> Check<Vec<OffsetEntry>> {
        let (Some(a), Some(b)) = (self.old.pattern(), self.new.pattern()) else {
            return bad("Enter a hexpattern (without wildcards). Example:  AB 12 CD 34 EF");
        };
        if a.len() != b.len() {
            return bad("Both patterns must have the same length.");
        }
        if a.fixed() < a.len() || b.fixed() < b.len() {
            return bad("Wildcards are not allowed here.");
        }
        let pairs = a.0.iter().flatten().zip(b.0.iter().flatten()).zip(self.offset.value()..);
        let changed = pairs.filter(|((x, y), _)| x != y);
        Check::Done(changed.map(|((x, y), offset)| OffsetEntry { offset, old_byte: *x, new_byte: *y }).collect())
    }
}

// ---------------------------------------------------------------- Search & Replace

struct SnrEntryForm {
    search: PatternField,
    replace: PatternField,
    comment: String,
    all: bool,
    nth: u32,
}
impl Form<SnrEntry> for SnrEntryForm {
    fn title(&self) -> String {
        tr!("Edit Search and Replace Pattern").into()
    }
    fn width(&self) -> f32 {
        780.0
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        group(ui, "Search Pattern", |ui| self.search.ui(ui));
        group(ui, "Replace Pattern", |ui| self.replace.ui(ui));
        ui.columns(2, |ui| {
            group(&mut ui[0], "Comment", |ui| area(ui, &mut self.comment, 4));
            group(&mut ui[1], "Occurrence", |ui| {
                check(ui, &mut self.all, "Patch All").on_hover_text(tr!("check this if you want to patch all matches of a pattern"));
                ui.label(tr!("or..."));
                let n = DragValue::new(&mut self.nth).range(1..=1_000_000).prefix("# ").suffix(tr!(". match only"));
                ui.add_enabled(!self.all, n.update_while_editing(false))
            })
        });
    }
    fn check(&mut self, _: &mut Cx) -> Check<SnrEntry> {
        let Some(mut s) = self.search.pattern() else { return bad("Invalid Search Pattern") };
        let Some(mut r) = self.replace.pattern() else { return bad("Invalid Replace Pattern") };
        if s.fixed() == 0 {
            return bad("Can't use this search pattern: it only contains wildcards.");
        }
        if r.fixed() == 0 {
            return bad("The replace pattern changes nothing: it only contains wildcards.");
        }
        normalize_patterns(&mut s, &mut r);
        let nth = if self.all { 0 } else { self.nth };
        Check::Done(SnrEntry { search: s.to_string(), replace: r.to_string(), nth, comment: self.comment.clone() })
    }
}

pub struct SnrForm {
    m: SnrPatch,
    file: FileField,
    list: ListEditor<SnrEntry>,
    compare: Option<Dialog<(Vec<SnrEntry>, String)>>,
    occurrence: Option<Dialog<()>>,
    to_hex: Option<Dialog<String>>,
}
impl SnrForm {
    pub fn new(m: SnrPatch) -> Self {
        let text = |e: &SnrEntry, c| match c {
            0 => e.search.clone(),
            1 => e.replace.clone(),
            2 if e.nth == 0 => tr!("All").into(),
            2 => e.nth.to_string(),
            _ => one_line(&e.comment),
        };
        let editor = |e: &SnrEntry| -> Box<dyn Form<SnrEntry>> {
            Box::new(SnrEntryForm {
                search: PatternField(e.search.clone()),
                replace: PatternField(e.replace.clone()),
                comment: e.comment.clone(),
                all: e.nth == 0,
                nth: e.nth.max(1),
            })
        };
        let columns = vec![("Search Pattern", 3.0), ("Replace Pattern", 3.0), ("#", 0.8), ("Comment", 2.0)];
        let fresh = SnrEntry { nth: 1, ..Default::default() };
        let list = ListEditor::new(m.entries.clone(), fresh, columns, text, editor);
        Self { file: FileField::name(&m.target), list, m, compare: None, occurrence: None, to_hex: None }
    }
}
impl Form<Module> for SnrForm {
    fn title(&self) -> String {
        tr!("Search and Replace Patch").into()
    }
    fn width(&self) -> f32 {
        820.0
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        group(ui, "Target File", |ui| self.file.ui(ui, cx));
        ui.horizontal(|ui| {
            if ui.button(tr!("compare files")).clicked() {
                self.compare = Some(Dialog::new(CompareForm { original: FileField::path(""), patched: FileField::path("") }))
            }
            if ui.button(label("check &occurrence")).clicked() {
                let pattern = self.list.selection.current.and_then(|i| self.list.rows.get(i)).map_or("", |e| &e.search);
                self.occurrence = Some(Dialog::new(Occurrence::new(pattern, self.file.last.as_deref(), cx)))
            }
            if ui.button(label("String2&Hex")).clicked() {
                self.to_hex = Some(Dialog::new(TextToHex::default()))
            }
        });
        self.list.ui(ui, cx, 260.0);
        file_options(ui, &mut self.m.try_used, &mut self.m.keep_time, &mut self.m.fix_checksum);
        if let Some((entries, name)) = child(&mut self.compare, ui.ctx(), cx) {
            self.list.append(entries);
            if self.file.value().is_empty() {
                self.file.text = name
            }
        }
        child(&mut self.occurrence, ui.ctx(), cx);
        child(&mut self.to_hex, ui.ctx(), cx);
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        let target = self.file.value();
        with_target(&target, SnrPatch { target: target.clone(), entries: self.list.rows.clone(), ..self.m.clone() }.into())
    }
}

struct CompareForm {
    original: FileField,
    patched: FileField,
}
impl Form<(Vec<SnrEntry>, String)> for CompareForm {
    fn title(&self) -> String {
        tr!("Search and Replace - Compare Module").into()
    }
    fn width(&self) -> f32 {
        700.0
    }
    fn save_label(&self) -> &'static str {
        "Co&mpare"
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        group(ui, "Compare Files", |ui| {
            row(ui, "Original File:", |ui| self.original.ui(ui, cx).0);
            row(ui, "Patched File:", |ui| self.patched.ui(ui, cx).0)
        });
        let s = &mut cx.settings;
        group(ui, "Options", |ui| {
            check(ui, &mut s.compare_rules, "use x86 assembler wildcard-rules [only for PE and ELF files]")
                .on_hover_text(tr!("use this option only if you patched ONLY assembler code!"));
            ui.add_enabled_ui(s.compare_rules, |ui| {
                check(ui, &mut s.compare_memory, "instructions with memory addresses");
                check(ui, &mut s.compare_calls, "calls and long jumps");
                check(ui, &mut s.compare_conditional, "long conditional jumps")
            });
            row(ui, "minimum pattern length", |ui| ui.add(DragValue::new(&mut s.compare_length).range(4..=256)))
        });
    }
    fn check(&mut self, cx: &mut Cx) -> Check<(Vec<SnrEntry>, String)> {
        let Some(a) = cx.load(self.original.value()) else { return Check::Bad(String::new()) };
        let Some(b) = cx.load(self.patched.value()) else { return Check::Bad(String::new()) };
        let s = &cx.settings;
        let on = s.compare_rules;
        let rules = Rules {
            min_length: s.compare_length,
            memory: on && s.compare_memory,
            calls: on && s.compare_calls,
            conditional: on && s.compare_conditional,
        };
        match generate_patterns(&a, &b, &rules) {
            Err(e) => Check::Bad(e),
            Ok((entries, notes)) => {
                let mut text = tr!("COMPARISON DONE!\n%1 pattern(s) added.", entries.len());
                if !notes.is_empty() {
                    text += "\n\n";
                    text += &notes[..notes.len().min(20)].join("\n")
                }
                cx.alert(text);
                Check::Done((entries, paths::file_name(Path::new(&self.original.value()))))
            }
        }
    }
}

// ---------------------------------------------------------------- outils

/// Recherche un motif dans un fichier et liste ses positions.
pub struct Occurrence {
    pattern: PatternField,
    file: FileField,
    rows: Vec<[String; 4]>,
    selection: Selection,
    status: String,
    run: bool,
}
impl Occurrence {
    pub fn new(pattern: &str, file: Option<&Path>, cx: &Cx) -> Self {
        let file = FileField::path(&file.map_or(cx.settings.occurrence_file.clone(), paths::text));
        let run = !pattern.is_empty() && Path::new(&file.text).is_file();
        Self { pattern: PatternField(pattern.into()), file, rows: vec![], selection: Selection::default(), status: String::new(), run }
    }
    fn search(&mut self, cx: &mut Cx) {
        self.rows.clear();
        self.selection.set(None);
        let Some(p) = self.pattern.pattern().filter(|p| p.fixed() > 0) else { return cx.alert(tr!("Invalid pattern!")) };
        let Some(d) = cx.load(self.file.value()) else { return };
        cx.settings.occurrence_file = self.file.value();
        let hits = find_pattern(&d, &p, 0);
        let image = Image::parse(&d);
        for (i, &hit) in hits.iter().take(5000).enumerate() {
            let va = image.as_ref().and_then(|im| im.to_address(hit as u64, AddrMode::Va)).map_or(String::new(), hex);
            let context = Pattern(d[hit..d.len().min(hit + 16)].iter().map(|b| Some(*b)).collect());
            self.rows.push([(i + 1).to_string(), hex(hit as u64), va, context.to_string()])
        }
        self.status = if hits.is_empty() { tr!("nothing found!").into() } else { tr!("found %1 match(es)", hits.len()) }
    }
}
impl Form<()> for Occurrence {
    fn title(&self) -> String {
        tr!("Check Pattern Occurence").into()
    }
    fn width(&self) -> f32 {
        700.0
    }
    fn save_label(&self) -> &'static str {
        "&Exit"
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        row(ui, "Search Pattern", |ui| self.pattern.ui(ui));
        row(ui, "File", |ui| self.file.ui(ui, cx).0);
        if ui.button(label("&CHECK")).clicked() || std::mem::take(&mut self.run) {
            self.search(cx)
        }
        let rows = &self.rows;
        let columns = [("#", 0.5), ("RAW Offset", 1.0), ("VA", 1.4), ("Bytes", 4.0)];
        let e = table(ui, "hits", &columns, rows.len(), &mut self.selection, false, 280.0, |r, c| rows[r][c].clone());
        if let Some(i) = e.open {
            let r = &rows[i];
            ui.copy_text(if r[2].is_empty() { &r[1] } else { &r[2] }.clone())
        }
        ui.horizontal(|ui| {
            ui.label(&self.status);
            ui.weak(tr!("double click: copy the VA"))
        });
    }
    fn check(&mut self, _: &mut Cx) -> Check<()> {
        Check::Done(())
    }
}

/// Texte -> motif hexadécimal, copié à la fermeture.
#[derive(Default)]
pub struct TextToHex {
    text: String,
    unicode: bool,
    ctx: Option<Context>,
}
impl TextToHex {
    fn pattern(&self) -> String {
        let bytes: Vec<u8> =
            if self.unicode { self.text.encode_utf16().flat_map(u16::to_le_bytes).collect() } else { self.text.bytes().collect() };
        Pattern(bytes.into_iter().map(Some).collect()).to_string()
    }
}
impl Form<String> for TextToHex {
    fn title(&self) -> String {
        tr!("String2Hex").into()
    }
    fn save_label(&self) -> &'static str {
        "&EXIT (and copy to clipboard)"
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        self.ctx = Some(ui.ctx().clone());
        row(ui, "String", |ui| text(ui, &mut self.text));
        let shown = self.pattern();
        row(ui, "HexPattern", |ui| {
            read_only(ui, TextEdit::singleline(&mut shown.as_str()).font(TextStyle::Monospace).desired_width(f32::INFINITY))
        });
        check(ui, &mut self.unicode, "Unicode").on_hover_text(tr!("UTF-16, used by most Windows programs.\nUnchecked: UTF-8."));
    }
    fn check(&mut self, _: &mut Cx) -> Check<String> {
        let out = self.pattern();
        if let Some(ctx) = &self.ctx {
            ctx.copy_text(out.clone())
        }
        Check::Done(out)
    }
}
