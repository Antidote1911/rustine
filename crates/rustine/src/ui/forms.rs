//! Un formulaire par module.

use super::bytes::{Occurrence, TextToHex};
use super::kit::*;
use crate::review::{destination_text, folders, targets};
use eframe::egui::*;
use rustine_core::binary::{Image, *};
use rustine_core::model::{Event, *};
use rustine_core::regfile::parse_reg;
use rustine_core::text::{TextFile, apply_text, matches_regex};
use rustine_core::{Bytes, paths, payload};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

const REG64: &str = "Unchecked: the 32 bit view of the registry (WOW6432Node), used by 32 bit programs.";
const FILL_ALL: &str = "Please fill all fields with data!";
const SINGLE: &str = "Single-Wildcard-Mode -> '?'";
const MULTI: &str = "Multi-Wildcard-Mode -> '*'";
const KEY_HINT: &str = "HKEY_LOCAL_MACHINE\\SOFTWARE\\AnySoftware";

fn bits64(ui: &mut Ui, on: &mut bool) {
    check(ui, on, "64 Bit Registry").on_hover_text(tr!(REG64));
}
fn trimmed(s: &str) -> String {
    s.trim().into()
}
/// Nom d'une variable, sans les %.
fn variable(s: &str) -> String {
    s.replace('%', "").trim().into()
}

/// Le dialogue d'un module ; `project` propose les cibles et les dossiers des autres modules, `index` est sa place.
pub fn module_dialog(m: &Module, project: &Project, index: usize) -> Dialog<Module> {
    let m = m.clone();
    match m {
        Module::RegistryPaths(m) => Dialog::new(PathsForm::new(m)),
        Module::RegistryCheck(m) => Dialog::new(RegistryCheckForm(m)),
        Module::RegistryPatch(m) => Dialog::new(RegistryForm { m, picker: Picker::default() }),
        Module::OffsetPatch(m) => Dialog::new(super::bytes::OffsetForm::new(m)),
        Module::SnrPatch(m) => Dialog::new(super::bytes::SnrForm::new(m)),
        Module::TextPatch(m) => Dialog::new(TextForm::new(m)),
        Module::FileCheck(m) => Dialog::new(FileCheckForm::new(m)),
        Module::AttachedFile(m) => Dialog::new(FileForm::new(m, project)),
        Module::AttachedFolder(m) => Dialog::new(FolderForm::new(m, project)),
        Module::Event(m) => Dialog::new(EventForm::new(m, project, index)),
        Module::DeleteFile(m) => Dialog::new(DeleteForm(FileField::name(&m.target))),
        Module::MoveFile(m) => Dialog::new(MoveForm(FileField::name(&m.source), m)),
        Module::FileTime(mut m) => {
            if m.variable.is_empty() {
                m.variable = "time1".into()
            }
            Dialog::new(TimeForm(FileField::name(&m.target), m))
        }
        Module::FindNextFile(m) => Dialog::new(FindForm(m)),
        Module::LogMessage(m) => Dialog::new(LogForm(m)),
        Module::WindowsCheck(m) => Dialog::new(WindowsForm(m)),
        Module::Loader(m) => Dialog::new(LoaderForm::new(m)),
        Module::SetFolder(m) => Dialog::new(SetFolderForm::new(m)),
    }
}

// ---------------------------------------------------------------- texte

const TEXT_MODES: [(TextMode, &str); 4] = [
    (TextMode::Replace, "replace"),
    (TextMode::InsertBefore, "insert before"),
    (TextMode::InsertAfter, "insert after"),
    (TextMode::Delete, "delete"),
];

struct TextEntryForm(TextEntry);
impl Form<TextEntry> for TextEntryForm {
    fn title(&self) -> String {
        tr!("Edit Text-Patch").into()
    }
    fn width(&self) -> f32 {
        660.0
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        let e = &mut self.0;
        group(ui, "Find Text", |ui| area(ui, &mut e.find, 5));
        group(ui, "Replace Text", |ui| area(ui, &mut e.replace, 5));
        ui.columns(2, |ui| {
            group(&mut ui[0], "Search Options", |ui| {
                check(ui, &mut e.whole_word, "match whole word only");
                check(ui, &mut e.case_sensitive, "case sensitive");
                check(ui, &mut e.find_env, "resolve environment variables");
                ui.add_enabled_ui(!e.regex, |ui| {
                    check(ui, &mut e.single_wildcard, SINGLE);
                    check(ui, &mut e.multi_wildcard, MULTI)
                });
                check(ui, &mut e.regex, "Regular Expression")
                    .on_hover_text(tr!("In the replace text, $1 or ${1} is the first group and $0 the whole match."));
            });
            group(&mut ui[1], "Replace/Insert Options", |ui| {
                for (mode, name) in TEXT_MODES {
                    ui.radio_value(&mut e.mode, mode, tr!(name));
                }
                check(ui, &mut e.user_input, "user input")
                    .on_hover_text(tr!("The patcher asks the user for the text.\n'Replace Text' is then the question."));
                ui.push_id("replace", |ui| check(ui, &mut e.replace_env, "resolve environment variables"));
            })
        });
    }
    fn check(&mut self, _: &mut Cx) -> Check<TextEntry> {
        let mut e = self.0.clone();
        e.single_wildcard &= !e.regex;
        e.multi_wildcard &= !e.regex;
        match apply_text(&mut String::new(), &e) {
            Err(error) => Check::Bad(error),
            Ok(_) => Check::Done(e),
        }
    }
}
fn text_options(e: &TextEntry) -> String {
    let mut o = vec![TEXT_MODES[e.mode as usize].1];
    for (on, name) in [(e.regex, "regex"), (e.user_input, "user input"), (e.whole_word, "whole word"), (!e.case_sensitive, "ignore case")] {
        if on {
            o.push(name)
        }
    }
    o.into_iter().map(crate::i18n::tr).collect::<Vec<_>>().join(", ")
}

struct TextForm {
    m: TextPatch,
    file: FileField,
    list: ListEditor<TextEntry>,
    test: Picker,
}
impl TextForm {
    fn new(m: TextPatch) -> Self {
        let columns = vec![("Find Text", 2.0), ("Replace Text", 2.0), ("options", 1.6)];
        let text = |e: &TextEntry, c| match c {
            0 => one_line(&e.find),
            1 => one_line(&e.replace),
            _ => text_options(e),
        };
        let list = ListEditor::new(m.entries.clone(), TextEntry::default(), columns, text, |e| Box::new(TextEntryForm(e.clone())));
        Self { file: FileField::name(&m.target), list, m, test: Picker::default() }
    }
    fn occurrences(&self, path: &Path, cx: &mut Cx) {
        let Some(data) = cx.load(path) else { return };
        let mut f = TextFile::decode(&data);
        let line = |(i, e): (usize, &TextEntry)| {
            let result = match apply_text(&mut f.text, e) {
                Ok(n) => tr!("%1 match(es)", n),
                Err(error) => error,
            };
            format!("#{}: {result}", i + 1)
        };
        let out: Vec<String> = self.list.rows.iter().enumerate().map(line).collect();
        cx.alert(if out.is_empty() { tr!("nothing found!").into() } else { out.join("\n") })
    }
}
impl Form<Module> for TextForm {
    fn title(&self) -> String {
        tr!("Text Patch").into()
    }
    fn width(&self) -> f32 {
        800.0
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        group(ui, "Target File", |ui| self.file.ui(ui, cx));
        self.list.ui(ui, cx, 220.0);
        check(ui, &mut self.m.try_used, "try patching &used file");
        check(ui, &mut self.m.keep_time, "keep original file time");
        if ui.button(label("check &occurrence")).clicked() {
            match self.file.last.clone() {
                Some(p) => self.occurrences(&p, cx),
                None => self.test.open(ui.ctx(), cx, Want::File, "Open", "files", ""),
            }
        }
        if let Some(p) = self.test.poll_one(cx) {
            self.occurrences(&p, cx)
        }
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        Check::Done(TextPatch { target: self.file.value(), entries: self.list.rows.clone(), ..self.m.clone() }.into())
    }
}

// ---------------------------------------------------------------- registre

struct RegistryForm {
    m: RegistryPatch,
    picker: Picker,
}
impl Form<Module> for RegistryForm {
    fn title(&self) -> String {
        tr!("Registry Patch").into()
    }
    fn width(&self) -> f32 {
        800.0
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        area(ui, &mut self.m.text, 20).on_hover_text(tr!("\"Username\"=\"$Please enter your username$\"  asks the user for a value."));
        ui.horizontal(|ui| {
            check(ui, &mut self.m.resolve_env, "Resolve Environment Variables");
            bits64(ui, &mut self.m.reg64);
            if ui.button(label("&Import")).clicked() {
                self.picker.open(ui.ctx(), cx, Want::File, "import a *.reg file", "files", tr!("Registry (*.reg);;All files (*)"))
            }
        });
        if let Some(d) = self.picker.poll_one(cx).and_then(|p| cx.load(p)) {
            self.m.text = TextFile::decode(&d).text
        }
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        let m = self.m.clone();
        match parse_reg(&m.text, &mut |s| Some(s.into())) {
            // Une valeur peut venir d'une question ou d'une variable : connue seulement à l'exécution.
            Err(e) if m.text.contains(['$', '%']) => Check::Ask(e + tr!("\n\nSave anyway?"), m.into()),
            Err(e) => Check::Bad(e),
            Ok(_) => Check::Done(m.into()),
        }
    }
}

struct PathEntryForm(RegistryPathEntry);
impl Form<RegistryPathEntry> for PathEntryForm {
    fn title(&self) -> String {
        tr!("Edit Registry Value Data").into()
    }
    fn width(&self) -> f32 {
        660.0
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        let e = &mut self.0;
        row(ui, "Environment Variable Name", |ui| text(ui, &mut e.variable))
            .on_hover_text(tr!("enter here the name of your custom environment variable"));
        row(ui, "Registry Key", |ui| hinted(ui, &mut e.key, KEY_HINT));
        row(ui, "Name of Registry Value", |ui| text(ui, &mut e.value))
            .on_hover_text(tr!("enter here the name of the value.\nenter nothing to read the default value."));
        check(ui, &mut e.trim, "Trim to path").on_hover_text(tr!("Received path will be trimmed\nC:\\Folder\\File.exe  ->  C:\\Folder"));
    }
    fn check(&mut self, _: &mut Cx) -> Check<RegistryPathEntry> {
        let e = &self.0;
        let e = RegistryPathEntry { variable: variable(&e.variable), key: trimmed(&e.key), ..e.clone() };
        if e.variable.is_empty() || e.key.is_empty() { bad(FILL_ALL) } else { Check::Done(e) }
    }
}
struct PathsForm {
    list: ListEditor<RegistryPathEntry>,
    reg64: bool,
}
impl PathsForm {
    fn new(m: RegistryPaths) -> Self {
        let columns = vec![("Environment Variable Name", 1.3), ("Registry Key", 2.0), ("Registry Value", 1.0), ("Trim To Path", 0.8)];
        let text = |e: &RegistryPathEntry, c| match c {
            0 => e.variable.clone(),
            1 => e.key.clone(),
            2 => e.value.clone(),
            _ => if e.trim { tr!("yes") } else { "" }.into(),
        };
        let list = ListEditor::new(m.entries, RegistryPathEntry::default(), columns, text, |e| Box::new(PathEntryForm(e.clone())));
        Self { list, reg64: m.reg64 }
    }
}
impl Form<Module> for PathsForm {
    fn title(&self) -> String {
        tr!("Get Registry Value").into()
    }
    fn width(&self) -> f32 {
        800.0
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        self.list.ui(ui, cx, 280.0);
        bits64(ui, &mut self.reg64)
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        Check::Done(RegistryPaths { reg64: self.reg64, entries: self.list.rows.clone() }.into())
    }
}

struct RegistryCheckForm(RegistryCheck);
impl Form<Module> for RegistryCheckForm {
    fn title(&self) -> String {
        tr!("Registry Check").into()
    }
    fn save_label(&self) -> &'static str {
        "&OK"
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        const TYPES: [(u32, &str); 7] = [
            (ANY_TYPE, "any"),
            (1, "REG_SZ"),
            (2, "REG_EXPAND_SZ"),
            (3, "REG_BINARY"),
            (4, "REG_DWORD"),
            (7, "REG_MULTI_SZ"),
            (11, "REG_QWORD"),
        ];
        const QUERIES: [(RegQuery, &str); 7] = [
            (RegQuery::KeyExists, "key exists"),
            (RegQuery::KeyMissing, "key does not exist"),
            (RegQuery::ValueExists, "value exists"),
            (RegQuery::ValueMissing, "value does not exist"),
            (RegQuery::Equals, "value is equal to"),
            (RegQuery::Differs, "value is not equal to"),
            (RegQuery::Regex, "value matches regex"),
        ];
        let m = &mut self.0;
        let key_only = matches!(m.query, RegQuery::KeyExists | RegQuery::KeyMissing);
        let equal = matches!(m.query, RegQuery::Equals | RegQuery::Differs);
        let compared = equal || m.query == RegQuery::Regex;
        group(ui, "Path and Value", |ui| {
            row(ui, "Path", |ui| hinted(ui, &mut m.key, KEY_HINT));
            ui.add_enabled_ui(!key_only, |ui| {
                row(ui, "Value Name", |ui| text(ui, &mut m.value));
                row(ui, "Type", |ui| choice(ui, "type", &mut m.kind, &TYPES))
            })
        });
        group(ui, "Query Options", |ui| {
            choice(ui, "query", &mut m.query, &QUERIES);
            ui.add_enabled_ui(compared, |ui| text(ui, &mut m.expected));
            ui.add_enabled_ui(equal, |ui| {
                check(ui, &mut m.single_wildcard, SINGLE);
                check(ui, &mut m.multi_wildcard, MULTI)
            });
            ui.add_enabled_ui(compared, |ui| check(ui, &mut m.case_sensitive, "case sensitive"))
        });
        bits64(ui, &mut m.reg64)
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        let m = RegistryCheck { key: trimmed(&self.0.key), ..self.0.clone() };
        if m.key.is_empty() {
            return bad(FILL_ALL);
        }
        match matches_regex("", &m.expected, true) {
            Err(e) if m.query == RegQuery::Regex => Check::Bad(e),
            _ => Check::Done(m.into()),
        }
    }
}

// ---------------------------------------------------------------- fichiers

struct FileCheckForm {
    m: FileCheck,
    file: FileField,
    size: HexField,
    crc: HexField,
    offset: HexField,
    pattern: PatternField,
    to_hex: Option<Dialog<String>>,
    occurrence: Option<Dialog<()>>,
}
impl FileCheckForm {
    fn new(m: FileCheck) -> Self {
        Self {
            file: FileField::name(&m.target),
            size: HexField::new(m.size),
            crc: HexField::new(m.crc.into()),
            offset: HexField::always(m.offset),
            pattern: PatternField(m.pattern.clone()),
            to_hex: None,
            occurrence: None,
            m,
        }
    }
}
impl Form<Module> for FileCheckForm {
    fn title(&self) -> String {
        tr!("File Check").into()
    }
    fn save_label(&self) -> &'static str {
        "&OK"
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let picked = group(ui, "File", |ui| self.file.ui(ui, cx).1);
        if let Some(d) = picked.and_then(|p| payload::read_file(&p)) {
            // valeurs du fichier choisi
            self.size = HexField::always(d.len() as u64);
            self.crc = HexField::always(crc32(&d).into());
            self.m.md5 = md5(&d)
        }
        let m = &mut self.m;
        group(ui, "Query Options", |ui| {
            ui.add_enabled(false, Checkbox::new(&mut true, tr!("File Exist"))); // condition de toutes les autres
            check(ui, &mut m.writable, "Write Access");
            let line = |ui: &mut Ui, on: &mut bool, name: &str, field: &mut dyn FnMut(&mut Ui)| {
                ui.horizontal(|ui| {
                    ui.allocate_ui(vec2(170.0, 20.0), |ui| {
                        ui.set_width(170.0);
                        check(ui, on, name)
                    });
                    ui.add_enabled_ui(*on, |ui| field(ui))
                });
            };
            line(ui, &mut m.check_size, "Filesize", &mut |ui| drop(self.size.ui(ui)));
            line(ui, &mut m.check_crc, "CRC32", &mut |ui| drop(self.crc.ui(ui)));
            line(ui, &mut m.check_md5, "MD5", &mut |ui| {
                super::kit::field(ui, TextEdit::singleline(&mut m.md5).font(TextStyle::Monospace).desired_width(f32::INFINITY));
            });
            line(ui, &mut m.check_pattern, "Bytepattern Signature", &mut |ui| drop(self.pattern.ui(ui)));
            line(ui, &mut m.at_offset, "At Offset", &mut |ui| drop(self.offset.ui(ui)));
            ui.horizontal(|ui| {
                if ui.button(tr!("Text to Hex")).clicked() {
                    self.to_hex = Some(Dialog::new(TextToHex::default()))
                }
                if ui.button(label("check &occurrence")).clicked() {
                    self.occurrence = Some(Dialog::new(Occurrence::new(&self.pattern.0, self.file.last.as_deref(), cx)))
                }
            })
        });
        if let Some(s) = child(&mut self.to_hex, ui.ctx(), cx).filter(|s| !s.is_empty()) {
            self.pattern.0 = s;
            self.m.check_pattern = true
        }
        child(&mut self.occurrence, ui.ctx(), cx);
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        let m = FileCheck {
            target: self.file.value(),
            size: self.size.value(),
            crc: self.crc.value() as u32,
            md5: trimmed(&self.m.md5),
            pattern: self.pattern.0.clone(),
            offset: self.offset.value(),
            ..self.m.clone()
        };
        if m.target.is_empty() {
            bad("No Filename")
        } else if m.check_md5 && (m.md5.len() != 32 || !m.md5.bytes().all(|b| b.is_ascii_hexdigit())) {
            bad("Invalid MD5 (32 hexadecimal digits).")
        } else if m.check_pattern && self.pattern.pattern().is_none() {
            bad("Invalid pattern!")
        } else {
            Check::Done(m.into())
        }
    }
}

/// Où se trouvent les dossiers connus, pour l'aperçu. Même ordre que KnownFolder.
const KNOWN_PLACES: [(&str, &str); KNOWN_FOLDER_NAMES.len()] = [
    ("%USERPROFILE%", "~"),
    ("%APPDATA%", "~/.config"),
    ("%LOCALAPPDATA%", "~/.local/share"),
    ("%USERPROFILE%\\Documents", "~/Documents"),
    ("%USERPROFILE%\\Desktop", "~/Desktop"),
    ("%USERPROFILE%\\Downloads", "~/Downloads"),
    ("%TEMP%", "/tmp"),
    ("%ProgramFiles%", "/opt"),
];
fn known_choice(ui: &mut Ui, id: &str, known: &mut KnownFolder) -> Response {
    let items: Vec<_> = KnownFolder::ALL.iter().map(|k| (*k, KNOWN_FOLDER_NAMES[*k as usize])).collect();
    let r = choice(ui, id, known, &items);
    let (windows, linux) = KNOWN_PLACES[*known as usize];
    r.on_hover_text(format!("Windows: {windows}\nLinux: {linux}"))
}

/// Choix de la destination, commun au fichier joint et au dossier joint (sans nom de fichier).
struct Place {
    folder: bool,
    to: Destination,
    known: KnownFolder,
    target: String,
    variable: String,
    /// Hors du chemin libre, le sous-dossier et le nom ont chacun leur champ.
    sub: String,
    name: String,
    targets: Vec<String>,
    variables: Vec<String>,
}
impl Place {
    fn new(project: &Project, to: Destination, path: &str, base: &str, known: KnownFolder, folder: bool) -> Self {
        let (targets, variables) = (targets(&project.modules), folders(&project.modules));
        let pick = |wanted, all: &[String]| if to == wanted { base.into() } else { all.first().cloned().unwrap_or_default() };
        let (target, variable) = (pick(Destination::Target, &targets), pick(Destination::Variable, &variables));
        let mut p = Self { folder, to, known, target, variable, sub: String::new(), name: path.into(), targets, variables };
        if to != Destination::Path {
            p.split()
        }
        p
    }
    fn split(&mut self) {
        let s = self.name.replace('\\', "/");
        let cut = if self.folder { Some(s.len()) } else { s.rfind('/') };
        self.sub = cut.map_or(String::new(), |c| s[..c].into());
        self.name = cut.map_or(s.clone(), |c| s.get(c + 1..).unwrap_or("").into())
    }
    fn base(&self) -> String {
        match self.to {
            Destination::Target => trimmed(&self.target),
            Destination::Variable => variable(&self.variable),
            _ => String::new(),
        }
    }
    fn path(&self) -> String {
        if self.to == Destination::Path {
            return trimmed(&self.name);
        }
        let sub = self.sub.trim().replace('\\', "/");
        let sub = sub.trim_end_matches('/');
        match (self.folder, sub) {
            (true, _) => sub.into(),
            (_, "") => trimmed(&self.name),
            _ => format!("{sub}/{}", self.name.trim()),
        }
    }
    /// Nom du fichier ou du dossier chargé, si le champ est vide.
    fn suggest(&mut self, name: &str) {
        let field = if self.folder && self.to != Destination::Path { &mut self.sub } else { &mut self.name };
        if field.trim().is_empty() {
            *field = name.into()
        }
    }
    fn complete(&self) -> bool {
        !matches!(self.to, Destination::Target | Destination::Variable) || !self.base().is_empty()
    }
    fn ui(&mut self, ui: &mut Ui, extra: impl FnOnce(&mut Ui)) {
        const PLACES: [(Destination, &str); 6] = [
            (Destination::Patcher, "Folder of the patcher"),
            (Destination::Target, "Next to a target"),
            (Destination::Known, "System folder"),
            (Destination::Variable, "Folder of a variable ([Set Folder])"),
            (Destination::Ask, "Folder chosen by the user"),
            (Destination::Path, "Free path"),
        ];
        let before = self.to;
        let r = row(ui, "Export to", |ui| choice(ui, "to", &mut self.to, &PLACES));
        if self.to == Destination::Ask {
            r.on_hover_text(tr!("asked once for all the attached files"));
        }
        match (before == Destination::Path, self.to == Destination::Path) {
            // le sous-dossier rejoint le chemin libre, et inversement
            (false, true) => {
                let sub = std::mem::take(&mut self.sub);
                let sub = sub.trim();
                if self.folder {
                    self.name = sub.into()
                } else if !sub.is_empty() {
                    self.name = format!("{sub}/{}", self.name.trim())
                }
            }
            (true, false) => self.split(),
            _ => {}
        }
        let free = self.to == Destination::Path;
        match self.to {
            Destination::Target => drop(row(ui, "Target", |ui| suggested(ui, &mut self.target, &self.targets))),
            Destination::Variable => drop(row(ui, "Variable", |ui| suggested(ui, &mut self.variable, &self.variables))),
            Destination::Known => drop(row(ui, "Folder", |ui| known_choice(ui, "known", &mut self.known))),
            _ => {}
        }
        if !free {
            row(ui, "Subfolder", |ui| hinted(ui, &mut self.sub, tr!("none")))
                .on_hover_text(tr!("created if needed:\n  plugins\n  data/lang/fr\n  ../mods"));
        }
        if !self.folder || free {
            let (name, help) = if self.folder {
                ("Path", "'mods'\n'%APPDATA%\\Game\\mods'\n'%rustine_last_path%/mods'")
            } else {
                ("Filename", "'myfile.exe'\n'%windir%\\system32\\myfile.exe'\n'subfolder/myfile.exe'\n'%rustine_last_path%/myfile.exe'")
            };
            row(ui, name, |ui| text(ui, &mut self.name)).on_hover_text(help);
        }
        extra(ui);
        let path = self.path();
        let shown = if self.to == Destination::Known {
            let (windows, linux) = KNOWN_PLACES[self.known as usize];
            format!("Windows: {windows}\\{}\nLinux: {linux}/{path}", path.replace('/', "\\"))
        } else {
            destination_text(&path, self.to, &self.base(), self.known)
        };
        row(ui, "Result", |ui| ui.add(Label::new(shown).wrap()));
    }
}

const EXISTS: [(IfExists, &str); 5] = [
    (IfExists::Ask, "ask the user"),
    (IfExists::Overwrite, "overwrite"),
    (IfExists::Skip, "keep the existing file"),
    (IfExists::Rename, "export under another name"),
    (IfExists::Different, "overwrite if different"),
];
fn exists_choice(ui: &mut Ui, rule: &mut IfExists, folder: bool) -> Response {
    let r = choice(ui, "exists", rule, &EXISTS);
    match rule {
        IfExists::Ask if folder => r.on_hover_text(tr!("a single question for the whole folder")),
        IfExists::Rename => r.on_hover_text(tr!("file (1).txt, file (2).txt...")),
        _ => r,
    }
}

#[cfg(unix)]
pub fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata().is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}
#[cfg(not(unix))]
pub fn is_executable(p: &Path) -> bool {
    p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"))
}

struct FileForm {
    m: AttachedFile,
    place: Place,
    rule: IfExists,
    source: Option<PathBuf>,
    load: Picker,
    export: Picker,
}
impl FileForm {
    fn new(m: AttachedFile, project: &Project) -> Self {
        // Nouveau module : le choix le plus simple. Un ancien chemin reste libre, tel quel.
        let fresh = m == AttachedFile::default();
        let to = if fresh { Destination::Patcher } else { m.to };
        let place = Place::new(project, to, &m.path, &m.base, m.known, false);
        Self { place, rule: m.rule(), m, source: None, load: Picker::default(), export: Picker::default() }
    }
}
impl Form<Module> for FileForm {
    fn title(&self) -> String {
        tr!("Attached File").into()
    }
    fn width(&self) -> f32 {
        620.0
    }
    fn save_label(&self) -> &'static str {
        "&OK"
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let m = &mut self.m;
        group(ui, "Destination", |ui| self.place.ui(ui, |_| {}));
        group(ui, "File", |ui| {
            ui.horizontal(|ui| {
                if ui.button(label("&load")).clicked() {
                    self.load.open(ui.ctx(), cx, Want::File, "Open", "files", "")
                }
                if ui.button(label("&export file")).clicked() {
                    let name = paths::file_name(Path::new(&self.place.path()));
                    self.export.open(ui.ctx(), cx, Want::Save(name), "Export", "files", "")
                }
                let r = ui.label(tr!("%1 Byte", m.data.len()));
                if let Some(p) = &self.source {
                    r.on_hover_text(paths::text(p));
                }
            })
        });
        let dropped = (!cx.dropped.is_empty()).then(|| cx.dropped.remove(0));
        if let Some(p) = self.load.poll_one(cx).or(dropped)
            && let Some(d) = cx.load(&p)
        {
            m.data = d;
            self.place.suggest(&paths::file_name(&p));
            self.source = Some(p)
        }
        if let Some(p) = self.export.poll_one(cx)
            && !payload::write_file(&p, &m.data)
        {
            cx.alert(tr!("Can't write file to disk!"))
        }
        group(ui, "File Attributes", |ui| {
            let a = &mut m.attributes;
            let boxes = [
                (&mut a.hidden, "hidden", true),
                (&mut a.readonly, "readonly", false),
                (&mut a.system, "system", true),
                (&mut a.compressed, "compressed", true),
                (&mut a.archive, "archive", true),
                (&mut a.executable, "executable (Linux)", false),
            ];
            ui.horizontal_wrapped(|ui| {
                for (on, name, windows) in boxes {
                    let r = check(ui, on, name);
                    if windows {
                        r.on_hover_text(tr!("Windows only"));
                    }
                }
            })
        });
        group(ui, "execute file - settings", |ui| {
            check(ui, &mut m.execute, "execute file after export");
            ui.add_enabled_ui(m.execute, |ui| {
                ui.horizontal(|ui| {
                    check(ui, &mut m.wait, "wait for process")
                        .on_hover_text(tr!("...the patcher will continue patching\nafter the executed file terminates!"));
                    check(ui, &mut m.delete_after, "delete after execute")
                });
                row(ui, "commandline parameters", |ui| text(ui, &mut m.parameters))
                    .on_hover_text(tr!("...you can use the environment variable:\n%rustine_last_file% for last patched file"))
            })
        });
        let free = self.place.to == Destination::Path;
        ui.add_enabled_ui(free, |ui| {
            check(ui, &mut m.select_path, "select exportpath").on_hover_text(tr!("...let the user of the patcher choose the exportpath"))
        });
        // le sélecteur demande déjà
        ui.add_enabled_ui(!(free && m.select_path), |ui| row(ui, "If the file exists", |ui| exists_choice(ui, &mut self.rule, false)));
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        let place = &self.place;
        let select_path = self.m.select_path && place.to == Destination::Path;
        let name = place.name.trim();
        if name.is_empty() && !select_path {
            return bad("Please enter a filename or check 'select exportpath' !");
        }
        if name.ends_with(['/', '\\']) {
            return bad("No Filename");
        }
        if !place.complete() {
            return bad(FILL_ALL);
        }
        let m = AttachedFile {
            path: place.path(),
            to: place.to,
            base: place.base(),
            known: place.known,
            select_path,
            overwrite: self.rule == IfExists::Overwrite,
            if_exists: self.rule,
            ..self.m.clone()
        };
        if m.data.is_empty() {
            return Check::Ask(tr!("Do you want to save a zero byte file?").into(), m.into());
        }
        Check::Done(m.into())
    }
}

/// Contenu d'un dossier : fichiers et dossiers vides, triés. Les liens vers des dossiers ne sont pas suivis.
pub fn scan_folder(root: &Path) -> (Vec<PathBuf>, Vec<PathBuf>, u64) {
    let (mut files, mut empty, mut total) = (vec![], vec![], 0);
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let entries: Vec<PathBuf> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
        if entries.is_empty() && dir != root {
            empty.push(dir)
        }
        for p in entries {
            if paths::is_dir_itself(&p) {
                todo.push(p)
            } else if let Ok(m) = p.metadata()
                && m.is_file()
                && paths::file_name(&p) != ".rustine-added"
            {
                total += m.len();
                files.push(p)
            }
        }
    }
    files.sort();
    empty.sort();
    (files, empty, total)
}

struct FolderForm {
    m: AttachedFolder,
    place: Place,
    selection: Selection,
    picker: Picker,
    /// Gros dossier : à confirmer.
    big: Option<PathBuf>,
}
impl FolderForm {
    fn new(m: AttachedFolder, project: &Project) -> Self {
        let place = Place::new(project, m.to, &m.path, &m.base, m.known, true);
        Self { m, place, selection: Selection::default(), picker: Picker::default(), big: None }
    }
    fn load(&mut self, dir: &Path, cx: &mut Cx) {
        let (files, empty, _) = scan_folder(dir);
        let mut found = vec![];
        for p in files {
            // un dossier incomplet passerait inaperçu
            let Some(data) = cx.load(&p) else { return };
            found.push(FolderFile { path: paths::relative_to(&p, dir), data, executable: is_executable(&p) })
        }
        self.m.files = found;
        self.m.empty_folders = empty.iter().map(|p| paths::relative_to(p, dir)).collect();
        self.selection.set(None);
        self.place.suggest(&paths::file_name(dir))
    }
}
impl Form<Module> for FolderForm {
    fn title(&self) -> String {
        tr!("Attached Folder").into()
    }
    fn width(&self) -> f32 {
        800.0
    }
    fn save_label(&self) -> &'static str {
        "&OK"
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        group(ui, "Destination", |ui| self.place.ui(ui, |_| {}));
        let mut remove = false;
        ui.horizontal(|ui| {
            if ui.button(label("&load a folder")).clicked() {
                self.picker.open(ui.ctx(), cx, Want::Folder, "Folder to attach", "folders", "")
            }
            remove = ui.button(label("&Remove")).clicked();
            let bytes: usize = self.m.files.iter().map(|f| f.data.len()).sum();
            ui.label(tr!("%1 files, %2 bytes", self.m.files.len(), bytes))
        });
        let dropped = cx.dropped.iter().position(|p| p.is_dir()).map(|i| cx.dropped.remove(i));
        if let Some(dir) = self.picker.poll_one(cx).or(dropped) {
            if scan_folder(&dir).2 > 200 << 20 { self.big = Some(dir) } else { self.load(&dir, cx) }
        }
        if let Some(dir) = self.big.clone() {
            let text = tr!("This folder contains %1 MB. Every patch will be that big. Continue?", scan_folder(&dir).2 >> 20);
            if let Some(answer) = message(ui.ctx(), "big", &text, &["Yes", "No"]) {
                self.big = None;
                if answer == 0 {
                    self.load(&dir, cx)
                }
            }
        }
        let (files, empty) = (&self.m.files, &self.m.empty_folders);
        let cell = |r: usize, c: usize| match (files.get(r), c) {
            (Some(f), 0) => f.path.clone(),
            (Some(f), 1) => f.data.len().to_string(),
            (Some(f), _) => if f.executable { tr!("yes") } else { "" }.into(),
            (None, 0) => format!("{}/", empty[r - files.len()]),
            (None, 1) => tr!("empty folder").into(),
            _ => String::new(),
        };
        let columns = [("File", 3.0), ("Filesize", 1.0), ("executable (Linux)", 1.0)];
        let e = table(ui, "files", &columns, files.len() + empty.len(), &mut self.selection, true, 220.0, cell);
        if remove || e.delete {
            let count = self.m.files.len();
            for r in std::mem::take(&mut self.selection.rows).into_iter().rev() {
                if r < count {
                    self.m.files.remove(r);
                } else {
                    self.m.empty_folders.remove(r - count);
                }
            }
            self.selection.set(None)
        }
        row(ui, "If a file exists", |ui| exists_choice(ui, &mut self.m.if_exists, true));
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        let place = &self.place;
        if self.m.files.is_empty() && self.m.empty_folders.is_empty() {
            return bad("Load a folder first.");
        }
        if !place.complete() {
            return bad(FILL_ALL);
        }
        Check::Done(AttachedFolder { path: place.path(), to: place.to, base: place.base(), known: place.known, ..self.m.clone() }.into())
    }
}

struct DeleteForm(FileField);
impl Form<Module> for DeleteForm {
    fn title(&self) -> String {
        tr!("Delete File").into()
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        row(ui, "File", |ui| self.0.ui(ui, cx).0);
        note(ui, "The file is kept as *.bak and Restore puts it back.")
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        let target = self.0.value();
        if target.is_empty() { bad("No Filename") } else { Check::Done(DeleteFile { target }.into()) }
    }
}

struct MoveForm(FileField, MoveFile);
impl Form<Module> for MoveForm {
    fn title(&self) -> String {
        tr!("Move File").into()
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        row(ui, "File", |ui| self.0.ui(ui, cx).0);
        row(ui, "Move to", |ui| text(ui, &mut self.1.destination))
            .on_hover_text(tr!("new name, or a folder:\n  old/program.exe\n  %rustine_last_path%/old/"));
        check(ui, &mut self.1.overwrite, "overwrite existing file");
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        let m = MoveFile { source: self.0.value(), destination: trimmed(&self.1.destination), overwrite: self.1.overwrite };
        if m.source.is_empty() || m.destination.is_empty() { bad(FILL_ALL) } else { Check::Done(m.into()) }
    }
}

struct TimeForm(FileField, FileTime);
impl Form<Module> for TimeForm {
    fn title(&self) -> String {
        tr!("File Time").into()
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let m = &mut self.1;
        ui.radio_value(&mut m.write, false, tr!("read the dates of this file"));
        ui.radio_value(&mut m.write, true, tr!("write the dates read before to this file"));
        row(ui, "File", |ui| self.0.ui(ui, cx).0);
        row(ui, "Stored as", |ui| text(ui, &mut m.variable))
            .on_hover_text(tr!("any name: it links the module that reads the dates to the one that writes them"));
        ui.add_enabled_ui(m.write, |ui| {
            group(ui, "Dates", |ui| {
                check(ui, &mut m.created, "creation (Windows only)");
                check(ui, &mut m.accessed, "last access");
                check(ui, &mut m.modified, "last change")
            })
        });
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        let m = FileTime { target: self.0.value(), variable: trimmed(&self.1.variable), ..self.1.clone() };
        if m.target.is_empty() || m.variable.is_empty() { bad(FILL_ALL) } else { Check::Done(m.into()) }
    }
}

struct FindForm(FindNextFile);
impl Form<Module> for FindForm {
    fn title(&self) -> String {
        tr!("Find Next File").into()
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        let m = &mut self.0;
        row(ui, "Folder", |ui| hinted(ui, &mut m.folder, tr!("folder of the patcher")))
            .on_hover_text("%rustine_last_path%\n%windir%\\system32\nsubfolder");
        row(ui, "Filename", |ui| text(ui, &mut m.name)).on_hover_text("*.exe\nlib?.so*");
        check(ui, &mut m.subfolders, "search in subfolders");
        row(ui, "Variable", |ui| text(ui, &mut m.variable));
        note(
            ui,
            "Each time this module runs, the variable receives the next file. It fails when there are no more files. To patch them all:\n1. [Find Next File]\n2. [Event] if it fails: go to the end\n3. a patch whose target is %found_file%\n4. [Event] any result: go to 1",
        )
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        let m = &self.0;
        let m = FindNextFile { folder: trimmed(&m.folder), name: trimmed(&m.name), variable: variable(&m.variable), ..m.clone() };
        if m.name.is_empty() || m.variable.is_empty() { bad(FILL_ALL) } else { Check::Done(m.into()) }
    }
}

struct LogForm(LogMessage);
impl Form<Module> for LogForm {
    fn title(&self) -> String {
        tr!("Log Message").into()
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        area(ui, &mut self.0.text, 10);
        check(ui, &mut self.0.resolve_env, "resolve environment variables");
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        Check::Done(self.0.clone().into())
    }
}

/// La cible est un module : le studio recompte les pas quand la liste change.
struct EventForm {
    m: Event,
    at: usize,
    to: usize,
    targets: Vec<(usize, String)>,
}
impl EventForm {
    fn new(m: Event, project: &Project, at: usize) -> Self {
        let count = project.modules.len();
        let name = |i: usize| {
            let about = crate::review::description(project, i);
            format!("{}  {}  {}", i + 1, tr!(project.modules[i].title()), about.split_whitespace().collect::<Vec<_>>().join(" "))
        };
        let mut targets: Vec<_> = (0..count).filter(|&i| i != at).map(|i| (i, name(i))).collect();
        targets.push((count, tr!("the end of the patch").into()));
        let to = if m.stop { (at + 1).min(count) } else { event_destination(&m, at, count) };
        let to = if to == at { count } else { to };
        Self { m, at, to, targets }
    }
}
impl Form<Module> for EventForm {
    fn title(&self) -> String {
        tr!("Event").into()
    }
    fn width(&self) -> f32 {
        440.0
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        let m = &mut self.m;
        const WHEN: [(EventWhen, &str); 3] =
            [(EventWhen::Fails, "fails"), (EventWhen::Succeeds, "succeeds"), (EventWhen::Any, "any result")];
        row(ui, "if last module", |ui| choice(ui, "when", &mut m.when, &WHEN));
        ui.radio_value(&mut m.stop, true, tr!("stop patching"));
        ui.horizontal(|ui| {
            ui.radio_value(&mut m.stop, false, tr!("go to"));
            let shown = self.targets.iter().find(|t| t.0 == self.to).map_or("", |t| &*t.1);
            ui.add_enabled_ui(!m.stop, |ui| {
                ComboBox::from_id_salt("target").selected_text(shown).width(ui.available_width()).truncate().show_ui(ui, |ui| {
                    for (i, name) in &self.targets {
                        ui.selectable_value(&mut self.to, *i, name);
                    }
                })
            })
        });
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        let mut m = self.m.clone();
        if !m.stop {
            set_jump(&mut m, self.at, self.to)
        }
        Check::Done(m.into())
    }
}

struct WindowsForm(WindowsCheck);
impl Form<Module> for WindowsForm {
    fn title(&self) -> String {
        tr!("Check Windows Version").into()
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        let m = &mut self.0;
        const MATCH: [(VersionMatch, &str); 3] = [
            (VersionMatch::Exactly, "exactly"),
            (VersionMatch::AtLeast, "this version or newer"),
            (VersionMatch::AtMost, "this version or older"),
        ];
        let versions = WINDOWS_VERSIONS.map(|(name, build)| (build, name));
        if !versions.iter().any(|v| v.0 == m.build) {
            m.build = versions[0].0
        }
        row(ui, "Version", |ui| choice(ui, "version", &mut m.build, &versions));
        row(ui, "", |ui| choice(ui, "match", &mut m.version, &MATCH));
        let editions = [(WindowsEdition::Any, "any"), (WindowsEdition::Desktop, "Desktop"), (WindowsEdition::Server, "Server")];
        row(ui, "Edition", |ui| choice(ui, "edition", &mut m.edition, &editions));
        let processors = [(WindowsArch::Any, "any"), (WindowsArch::X64, "x64"), (WindowsArch::Arm64, "ARM64")];
        row(ui, "Processor", |ui| choice(ui, "arch", &mut m.arch, &processors));
        note(ui, "Always fails on Linux: with an [Event], a script can tell the two systems apart.")
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        Check::Done(self.0.clone().into())
    }
}

// ---------------------------------------------------------------- loader

struct MemoryForm {
    e: LoaderEntry,
    address: HexField,
    search: PatternField,
    replace: PatternField,
}
impl MemoryForm {
    fn new(e: &LoaderEntry) -> Self {
        Self {
            address: HexField::always(e.address),
            search: PatternField(e.search.clone()),
            replace: PatternField(e.replace.clone()),
            e: e.clone(),
        }
    }
}
impl Form<LoaderEntry> for MemoryForm {
    fn title(&self) -> String {
        tr!("Memory Patch").into()
    }
    fn width(&self) -> f32 {
        640.0
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        let e = &mut self.e;
        row(ui, "Library", |ui| hinted(ui, &mut e.library, tr!("the program itself")))
            .on_hover_text(tr!("Name of a library loaded by the program: engine.dll, libgame.so*"));
        ui.radio_value(&mut e.use_address, false, tr!("search the bytes"));
        ui.horizontal(|ui| {
            ui.radio_value(&mut e.use_address, true, tr!("at the address (RVA)"));
            ui.add_enabled_ui(e.use_address, |ui| self.address.ui(ui))
        });
        row(ui, "Search Pattern", |ui| self.search.ui(ui)).on_hover_text(tr!("With an address: the bytes expected there. Leave blank to skip the check,\nbut not for a packed program: it would be patched before it is unpacked."));
        row(ui, "Replace Pattern", |ui| self.replace.ui(ui));
        ui.add_enabled_ui(!e.use_address, |ui| row(ui, "Occurrence", |ui| occurrence(ui, &mut e.nth)));
    }
    fn check(&mut self, _: &mut Cx) -> Check<LoaderEntry> {
        let (s, r) = (self.search.pattern(), self.replace.pattern());
        let at = self.e.use_address;
        if at && !self.address.filled() {
            return bad(FILL_ALL);
        }
        match s {
            None if !(at && self.search.0.trim().is_empty()) => return bad("Invalid Search Pattern"),
            Some(s) if !at && s.fixed() == 0 => return bad("Can't use this search pattern: it only contains wildcards."),
            _ => {}
        }
        match r {
            None => return bad("Invalid Replace Pattern"),
            Some(r) if r.fixed() == 0 => return bad("The replace pattern changes nothing: it only contains wildcards."),
            _ => {}
        }
        Check::Done(LoaderEntry {
            library: trimmed(&self.e.library),
            address: self.address.value(),
            search: trimmed(&self.search.0),
            replace: trimmed(&self.replace.0),
            nth: if at { 0 } else { self.e.nth },
            use_address: at,
        })
    }
}
/// Toutes les occurrences, ou la n-ième.
pub fn occurrence(ui: &mut Ui, nth: &mut u32) -> Response {
    let all = |n: f64, _: RangeInclusive<usize>| if n == 0.0 { tr!("All").to_string() } else { format!("{n}") };
    let parse = |s: &str| if s == tr!("All") { Some(0.0) } else { s.trim().parse().ok() };
    ui.add(DragValue::new(nth).range(0..=1_000_000).custom_formatter(all).custom_parser(parse).update_while_editing(false))
}
/// Différences entre deux versions d'un programme : une modification par suite d'octets voisins.
#[derive(Default)]
struct LoaderCompare {
    original: FileField,
    patched: FileField,
    library: String,
}
impl Form<Vec<LoaderEntry>> for LoaderCompare {
    fn title(&self) -> String {
        tr!("Compare Files").into()
    }
    fn save_label(&self) -> &'static str {
        "&OK"
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        row(ui, "Original File:", |ui| self.original.ui(ui, cx).0);
        row(ui, "Patched File:", |ui| self.patched.ui(ui, cx).0);
        row(ui, "Library", |ui| hinted(ui, &mut self.library, tr!("the program itself")));
    }
    fn check(&mut self, cx: &mut Cx) -> Check<Vec<LoaderEntry>> {
        let Some(a) = cx.load(self.original.value()) else { return Check::Bad(String::new()) };
        let Some(b) = cx.load(self.patched.value()) else { return Check::Bad(String::new()) };
        match loader_differences(&a, &b, self.library.trim()) {
            Err(e) => bad(e),
            Ok((out, skipped)) => {
                if skipped > 0 {
                    cx.alert(tr!("%1 difference(s) are not loaded in memory and were skipped.", skipped))
                }
                if out.is_empty() { Check::Bad(String::new()) } else { Check::Done(out) }
            }
        }
    }
}
pub fn loader_differences(a: &Bytes, b: &Bytes, library: &str) -> Result<(Vec<LoaderEntry>, usize), &'static str> {
    if a == b {
        return Err("The files are identical.");
    }
    if Image::parse(a).is_none() || Image::parse(b).is_none() {
        return Err("Not a PE or ELF file.");
    }
    if a.len() != b.len() {
        return Err("The files have different sizes: they can't be compared for a loader.");
    }
    let (diff, skipped) = compare_files(a, b, AddrMode::Rva);
    if diff.len() > 100_000 {
        return Err("These files are too different.");
    }
    let one = |run: &[OffsetEntry]| {
        let join = |byte: fn(&OffsetEntry) -> u8| Pattern(run.iter().map(|e| Some(byte(e))).collect()).to_string();
        LoaderEntry {
            library: library.into(),
            use_address: true,
            address: run[0].offset,
            search: join(|e| e.old_byte),
            replace: join(|e| e.new_byte),
            nth: 0,
        }
    };
    Ok((diff.chunk_by(|x, y| y.offset == x.offset + 1).map(one).collect(), skipped))
}

struct LoaderForm {
    m: Loader,
    file: FileField,
    list: ListEditor<LoaderEntry>,
    compare: Option<Dialog<Vec<LoaderEntry>>>,
}
impl LoaderForm {
    fn new(m: Loader) -> Self {
        let columns = vec![("Library", 1.2), ("Address", 1.0), ("Search Pattern", 2.0), ("Replace Pattern", 2.0), ("Occurrence", 1.0)];
        let text = |e: &LoaderEntry, c| match c {
            0 => e.library.clone(),
            1 if e.use_address => hex(e.address),
            2 => e.search.clone(),
            3 => e.replace.clone(),
            4 if !e.use_address && e.nth == 0 => tr!("All").into(),
            4 if !e.use_address => e.nth.to_string(),
            _ => String::new(),
        };
        let list = ListEditor::new(m.entries.clone(), LoaderEntry::default(), columns, text, |e| Box::new(MemoryForm::new(e)));
        Self { file: FileField::name(&m.target), list, m, compare: None }
    }
}
impl Form<Module> for LoaderForm {
    fn title(&self) -> String {
        "Loader".into()
    }
    fn width(&self) -> f32 {
        800.0
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let m = &mut self.m;
        row(ui, "Program", |ui| self.file.ui(ui, cx).0);
        row(ui, "commandline parameters", |ui| text(ui, &mut m.parameters));
        row(ui, "search for at most", |ui| {
            let r = spin(ui, &mut m.timeout, 0..=3600, " s").on_hover_text(tr!("A packed program first unpacks itself, and some libraries are loaded late:\nthe bytes are searched until this time has passed."));
            check(ui, &mut m.wait, "wait for the end of the program");
            r
        });
        self.list.ui(ui, cx, 220.0);
        note(
            ui,
            "The program is started, then changed in memory: its file stays untouched. For a loader without a window, see the options under the patcher window.",
        );
        if ui.button(tr!("compare files")).clicked() {
            self.compare =
                Some(Dialog::new(LoaderCompare { original: FileField::path(""), patched: FileField::path(""), ..Default::default() }))
        }
        if let Some(found) = child(&mut self.compare, ui.ctx(), cx) {
            self.list.append(found)
        }
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        let m = Loader { target: self.file.value(), entries: self.list.rows.clone(), ..self.m.clone() };
        if m.target.is_empty() { bad("No Filename") } else { Check::Done(m.into()) }
    }
}

// ---------------------------------------------------------------- dossier de destination

const FROM: [(FolderFrom, &str); 3] =
    [(FolderFrom::Path, "Path"), (FolderFrom::Known, "System folder"), (FolderFrom::Registry, "Registry value")];

struct FolderEntryForm(FolderEntry);
impl Form<FolderEntry> for FolderEntryForm {
    fn title(&self) -> String {
        tr!("Folder to Try").into()
    }
    fn save_label(&self) -> &'static str {
        "&OK"
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        let e = &mut self.0;
        row(ui, "Search in", |ui| choice(ui, "from", &mut e.from, &FROM));
        match e.from {
            FolderFrom::Path => {
                row(ui, "Path", |ui| text(ui, &mut e.path))
                    .on_hover_text(tr!("a folder, or a file whose folder is taken:\n  C:\\Games\\Game\n  ~/.local/share/game\n  game.exe"));
            }
            FolderFrom::Known => {
                row(ui, "Folder", |ui| known_choice(ui, "known", &mut e.known));
            }
            FolderFrom::Registry => {
                row(ui, "Path", |ui| hinted(ui, &mut e.path, "HKEY_LOCAL_MACHINE\\SOFTWARE\\Game"))
                    .on_hover_text(tr!("registry key; the value may contain a folder, or a file of this folder"));
                row(ui, "Value", |ui| text(ui, &mut e.value));
                bits64(ui, &mut e.reg64)
            }
        }
        row(ui, "Subfolder", |ui| hinted(ui, &mut e.subfolder, tr!("none")));
    }
    fn check(&mut self, _: &mut Cx) -> Check<FolderEntry> {
        let mut e = FolderEntry { path: trimmed(&self.0.path), subfolder: trimmed(&self.0.subfolder), ..self.0.clone() };
        if e.from != FolderFrom::Registry {
            e.value.clear()
        }
        if e.from == FolderFrom::Known {
            e.path.clear()
        } else if e.path.is_empty() {
            return bad(FILL_ALL);
        }
        Check::Done(e)
    }
}

struct SetFolderForm {
    m: SetFolder,
    list: ListEditor<FolderEntry>,
}
impl SetFolderForm {
    fn new(m: SetFolder) -> Self {
        let text = |e: &FolderEntry, c| match (c, e.from) {
            (0, from) => tr!(FROM[from as usize].1).into(),
            (1, FolderFrom::Known) => tr!(KNOWN_FOLDER_NAMES[e.known as usize]).into(),
            (1, FolderFrom::Registry) => format!("{} : {}", e.path, e.value),
            (1, _) => e.path.clone(),
            _ => e.subfolder.clone(),
        };
        let columns = vec![("Search in", 1.0), ("Path", 2.4), ("Subfolder", 1.0)];
        let list = ListEditor::new(m.entries.clone(), FolderEntry::default(), columns, text, |e| Box::new(FolderEntryForm(e.clone())));
        Self { m, list }
    }
}
impl Form<Module> for SetFolderForm {
    fn title(&self) -> String {
        tr!("Set Folder").into()
    }
    fn width(&self) -> f32 {
        800.0
    }
    fn ui(&mut self, ui: &mut Ui, cx: &mut Cx) {
        row(ui, "Variable", |ui| text(ui, &mut self.m.variable))
            .on_hover_text(tr!("the other modules then use it in their paths: %folder%/data/file.txt"));
        row(ui, "Must contain", |ui| hinted(ui, &mut self.m.contains, tr!("no check")))
            .on_hover_text(tr!("a file or a folder found in the right folder:\n  game.exe\n  bin/game"));
        self.list.ui(ui, cx, 220.0);
        check(ui, &mut self.m.ask, "not found: ask the user to select the folder");
        note(
            ui,
            "The folders are tried in order and the first one that exists is kept. The module fails if none is right: an [Event] can handle it. Restore searches for the folder again, and may ask the question again.",
        )
    }
    fn check(&mut self, _: &mut Cx) -> Check<Module> {
        let m = SetFolder {
            variable: variable(&self.m.variable),
            contains: trimmed(&self.m.contains),
            entries: self.list.rows.clone(),
            ask: self.m.ask,
        };
        if m.variable.is_empty() {
            bad(FILL_ALL)
        } else if m.entries.is_empty() && !m.ask {
            bad("Add a folder to try, or let the user select it.")
        } else {
            Check::Done(m.into())
        }
    }
}
