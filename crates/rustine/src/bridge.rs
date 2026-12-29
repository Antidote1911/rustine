//! Le studio vu du C++ : voir `studio/src/bridge.h`. Chaque commande prend et rend du JSON ; les données lourdes
//! (fichiers joints, images, musique) restent ici. Un seul fil d'exécution appelle le pont.

use crate::build::{Options, Platform, create, stub};
use crate::compare::{Rules, generate_patterns};
use crate::document::{Document, read_project, versions};
use crate::fonts::{Installed, bake_file, family_of};
use crate::forms::*;
use crate::look::{After, Look, TEXTS, free_copy, layer_name, light, present};
use crate::player::Player;
use crate::review::{Review, description, destination_text, folders, review, targets};
use crate::settings::{Folders, Settings};
use crate::skins::*;
use crate::{cli, i18n, icon, time};
use rustine_core::binary::{Image, *};
use rustine_core::field::Field;
use rustine_core::json::{module_from_json, module_to_json};
use rustine_core::messages::{self, Language};
use rustine_core::model::*;
use rustine_core::skin::*;
use rustine_core::text::{TextFile, apply_text};
use rustine_core::{Bytes, paths, payload};
use rustine_render::{Pointer, Preview};
use serde_json::{Map, Value, json};
use std::ffi::{CString, OsStr, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};

type Reply = Result<Value, String>;

/// Champs trop lourds pour voyager à chaque changement.
const HEAVY: [&str; 6] = ["background", "logoImage", "glyphs", "imageA", "imageB", "extraLayers"];

struct Created {
    label: String,
    path: PathBuf,
    sha256: String,
}
enum Done {
    Created(Vec<Created>, Option<String>, PathBuf),
    Simulated(Result<(), String>, PathBuf, PathBuf),
    Exported(Result<PathBuf, String>),
}

pub struct Studio {
    folders: Folders,
    settings: Settings,
    document: Document,
    look: Look,
    player: Player,
    review: Review,
    journal: Vec<Created>,
    /// Module ouvert dans son formulaire.
    draft: Option<(usize, Module)>,
    fonts: Option<Installed>,
    /// Apparence avec la police en cours d'essai.
    baked: Option<Skin>,
    presets: Vec<Preview>,
    preset_texts: [String; 7],
    demo: Option<Preview>,
    trials: Option<(tempfile::TempDir, usize)>,
    job: Option<Receiver<Done>>,
    pixels: Vec<u32>,
    reply: CString,
}

fn blank(s: &Settings) -> Project {
    const MONTHS: [&str; 12] =
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let mut p = Project::default();
    let (y, m, d, _) = time::now();
    let today = format!("{} {d:02}, {y}", MONTHS[m as usize - 1]);
    (p.info.author, p.info.url, p.info.date) = (s.author.clone(), s.url.clone(), today);
    p
}
/// Lance un programme sans l'attendre.
fn run(program: &Path, arguments: &[&OsStr], dir: &Path) -> bool {
    let mut c = Command::new(program);
    c.args(arguments).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c.spawn().map(|mut child| std::thread::spawn(move || child.wait())).is_ok()
}
fn load(p: &Path) -> Result<Bytes, String> {
    if p.as_os_str().is_empty() {
        return Err(tr!("Please select a file!").into());
    }
    payload::read_file(p).ok_or_else(|| format!("{}{}", tr!("Can't access file!\n"), p.display()))
}
fn use_language(french: bool) {
    i18n::set_french(french);
    messages::set_language(if french { Language::French } else { Language::English })
}

/// Lecture des paramètres d'une commande.
struct Input(Value);
impl Input {
    fn text(&self, key: &str) -> &str {
        self.0[key].as_str().unwrap_or("")
    }
    fn path(&self, key: &str) -> PathBuf {
        self.text(key).into()
    }
    fn int(&self, key: &str) -> i32 {
        self.0[key].as_f64().unwrap_or(0.0) as i32
    }
    fn index(&self, key: &str) -> usize {
        self.0[key].as_u64().map_or(usize::MAX, |n| n as usize)
    }
    fn on(&self, key: &str) -> bool {
        self.0[key].as_bool().unwrap_or(false)
    }
    fn hex(&self, key: &str) -> u64 {
        parse_hex(self.text(key)).unwrap_or(0)
    }
    fn point(&self) -> (i32, i32) {
        (self.int("x"), self.int("y"))
    }
    fn rows(&self, key: &str) -> Vec<usize> {
        self.0[key].as_array().into_iter().flatten().filter_map(|v| Some(v.as_u64()? as usize)).collect()
    }
    fn paths(&self, key: &str) -> Vec<PathBuf> {
        self.0[key].as_array().into_iter().flatten().filter_map(|v| Some(v.as_str()?.into())).collect()
    }
}

/// Change la liste sans dérouter les sauts : `edit` fait subir le même sort aux modules et à leurs places d'origine.
fn reorder(modules: &mut Vec<Module>, edit: impl FnOnce(&mut Vec<Module>, &mut Vec<Option<usize>>)) {
    let targets = jump_targets(modules);
    let mut origin: Vec<_> = (0..modules.len()).map(Some).collect();
    edit(modules, &mut origin);
    keep_jumps(modules, &targets, &origin)
}

/// Sauts des événements, chacun dans un couloir : le plus court est le plus près de la liste.
fn jumps(modules: &[Module]) -> Value {
    let mut all: Vec<(usize, usize, EventWhen, usize)> = vec![];
    for (from, m) in modules.iter().enumerate() {
        if let Module::Event(e) = m
            && !e.stop
            && let to = event_destination(e, from, modules.len())
            && to != from
        {
            all.push((from, to, e.when, 0))
        }
    }
    let span = |j: &(usize, usize, EventWhen, usize)| (j.0.min(j.1), j.0.max(j.1));
    all.sort_by_key(|j| span(j).1 - span(j).0);
    for k in 0..all.len() {
        let (low, high) = span(&all[k]);
        let taken = |lane: usize| all[..k].iter().any(|o| o.3 == lane && span(o).0 <= high && low <= span(o).1);
        all[k].3 = (0..5).find(|&lane| !taken(lane)).unwrap_or(5) // au-delà, ils se partagent le dernier
    }
    all.iter().map(|j| json!({"from": j.0, "to": j.1, "when": j.2 as u32, "lane": j.3})).collect()
}

/// Une apparence sans ses images.
fn light_skin(s: &Skin) -> Value {
    let mut v = s.to_json();
    if let Some(o) = v.as_object_mut() {
        HEAVY.iter().for_each(|k| drop(o.remove(*k)))
    }
    v
}
/// Les champs présents remplacent ceux de l'apparence ; les images ne passent pas par là.
fn patched(s: &Skin, v: &Value) -> Skin {
    let mut s = s.clone();
    let mut v = v.clone();
    if let Some(o) = v.as_object_mut() {
        HEAVY.iter().for_each(|k| drop(o.remove(*k)))
    }
    s.set_json(&v);
    s.normalize();
    s
}

/// Un module sans le contenu de ses fichiers ni ses octets.
fn light_module(m: &Module) -> Value {
    let mut m = m.clone();
    let mut more = Map::new();
    match &mut m {
        Module::AttachedFile(f) => drop(more.insert("bytes".into(), std::mem::take(&mut f.data).len().into())),
        Module::AttachedFolder(f) => {
            let files = std::mem::take(&mut f.files);
            let files = files.iter().map(|f| json!({"path": f.path, "size": f.data.len(), "executable": f.executable}));
            more.insert("files".into(), files.collect());
        }
        Module::OffsetPatch(o) => drop(more.insert("count".into(), std::mem::take(&mut o.entries).len().into())),
        _ => {}
    }
    let mut v = m.to_json();
    if let Some(o) = v.as_object_mut() {
        match m {
            Module::AttachedFile(_) => drop(o.remove("data")),
            Module::OffsetPatch(_) => drop(o.remove("entries")),
            _ => {}
        }
        o.extend(more)
    }
    v
}
/// Le module saisi : les champs du formulaire sur ce qui est resté ici.
fn filled(draft: &Module, form: &Value) -> Module {
    let mut form = form.clone();
    if let Some(o) = form.as_object_mut() {
        let kept: &[&str] = match draft {
            Module::AttachedFile(_) => &["data"],
            Module::AttachedFolder(_) => &["files", "emptyFolders"],
            Module::OffsetPatch(_) => &["entries"],
            _ => &[],
        };
        kept.iter().for_each(|k| drop(o.remove(*k)))
    }
    macro_rules! on {
        ($($name:ident),*) => { match draft { $(Module::$name(m) => { let mut m = m.clone(); m.set_json(&form); m.into() })* } };
    }
    on!(
        RegistryPaths,
        RegistryCheck,
        RegistryPatch,
        OffsetPatch,
        SnrPatch,
        TextPatch,
        FileCheck,
        AttachedFile,
        Event,
        DeleteFile,
        MoveFile,
        FileTime,
        FindNextFile,
        LogMessage,
        WindowsCheck,
        Loader,
        SetFolder,
        AttachedFolder
    )
}

impl Studio {
    fn new(folders: Folders) -> Self {
        let settings = Settings::load(&folders.settings());
        use_language(settings.french);
        let document = Document::new(blank(&settings), None, false);
        let mut s = Self {
            folders,
            settings,
            document,
            look: Look::default(),
            player: Player::default(),
            review: Review::default(),
            journal: vec![],
            draft: None,
            fonts: None,
            baked: None,
            presets: vec![],
            preset_texts: Default::default(),
            demo: None,
            trials: None,
            job: None,
            pixels: vec![],
            reply: CString::default(),
        };
        s.refresh();
        s
    }

    // ------------------------------------------------ projet

    /// Le projet a changé : tout ce qui en dépend suit.
    fn refresh(&mut self) {
        self.look.rebuild(&mut self.document.project.info);
        self.player.set_music(&self.document.project.info.music);
        self.inspect()
    }
    fn inspect(&mut self) {
        self.review = review(&self.document.project, self.settings.linux, self.settings.windows)
    }
    fn changed(&mut self, key: &str) -> bool {
        let changed = self.document.changed(key);
        if changed {
            self.refresh()
        }
        changed
    }
    fn set_project(&mut self, p: Project, path: Option<PathBuf>, dirty: bool) {
        self.document = Document::new(p, path, dirty);
        self.look = Look::default();
        self.draft = None;
        self.refresh()
    }
    fn skin(&mut self) -> &mut Skin {
        &mut self.document.project.info.skin
    }
    fn set_skin(&mut self, mut s: Skin, key: &str) {
        s.normalize();
        *self.skin() = s;
        self.changed(key);
    }
    fn modules(&mut self) -> &mut Vec<Module> {
        &mut self.document.project.modules
    }
    fn save_settings(&self) {
        self.settings.save(&self.folders.settings())
    }
    fn state(&self) -> Value {
        let p = &self.document.project;
        let mark = |i: usize| {
            let start = format!("#{} ", i + 1);
            let has = |all: &[String]| all.iter().any(|t| t.starts_with(&start));
            if has(&self.review.errors) { 2 } else { i32::from(has(&self.review.warnings)) }
        };
        let modules: Vec<Value> = (p.modules.iter().enumerate())
            .map(|(i, m)| json!({"title": tr!(m.title()), "about": description(p, i), "mark": mark(i)}))
            .collect();
        let name = self.document.path.as_ref().map_or(tr!("*New Project*").to_string(), |p| paths::file_name(p));
        let journal: Vec<Value> =
            self.journal.iter().map(|c| json!({"label": c.label, "path": paths::text(&c.path), "sha256": c.sha256})).collect();
        json!({
            "name": name, "path": self.document.path.as_deref().map(paths::text), "dirty": self.document.dirty(),
            "undo": self.document.can_undo(), "redo": self.document.can_redo(),
            "modules": modules, "jumps": jumps(&p.modules), "errors": self.review.errors, "warnings": self.review.warnings,
            "journal": journal, "admin": p.info.admin, "loader": p.info.loader, "iconPath": p.info.icon_path,
            "icon": !p.info.icon.is_empty(), "musicPath": p.info.music_path, "music": !p.info.music.is_empty(),
        })
    }

    // ------------------------------------------------ fabrication

    fn work(&mut self, job: impl FnOnce() -> Done + Send + 'static) -> Reply {
        let (send, receive) = channel();
        std::thread::spawn(move || send.send(job()));
        self.job = Some(receive);
        Ok(Value::Null)
    }
    fn outputs(&self, chosen: &Path) -> (PathBuf, Vec<(Platform, PathBuf)>) {
        let text = paths::text(chosen);
        let cut = text.len().saturating_sub(4);
        let exe = text.get(cut..).is_some_and(|e| e.eq_ignore_ascii_case(".exe"));
        let base = if exe { PathBuf::from(&text[..cut]) } else { chosen.into() };
        let mut out = vec![];
        if self.settings.linux {
            out.push((Platform::Linux, base.clone()))
        }
        if self.settings.windows {
            out.push((Platform::Windows, paths::appended(&base, ".exe")))
        }
        (base, out)
    }
    fn create(&mut self, chosen: &Path) -> Reply {
        let (base, outputs) = self.outputs(chosen);
        self.settings.last_patch = Some(base.clone());
        self.save_settings();
        let s = &self.settings;
        let options = Options { packer: if s.pack { s.packer.clone() } else { String::new() }, protect: s.protect };
        let project = self.document.project.clone();
        self.work(move || {
            let mut done = vec![];
            for (platform, p) in outputs {
                match create(&project, platform, &p, &options) {
                    Ok(sha256) => {
                        let kb = p.metadata().map_or(0, |m| m.len()) / 1024;
                        let label = format!("{}  {}{}  ({kb} KB)", time::now().3, tr!("Patcher created: "), p.display());
                        done.push(Created { label, path: p, sha256 })
                    }
                    Err(e) => return Done::Created(done, Some(e), base),
                }
            }
            Done::Created(done, None, base)
        })
    }
    fn simulate(&mut self, dir: PathBuf) -> Reply {
        if self.trials.is_none() {
            self.trials = tempfile::tempdir().ok().map(|d| (d, 0))
        }
        let (folder, n) = self.trials.as_mut().ok_or(tr!("Can't write file to disk!"))?;
        *n += 1; // le précédent est peut-être encore ouvert
        let file = folder.path().join(format!("patch{n}{}", std::env::consts::EXE_SUFFIX));
        let project = self.document.project.clone();
        let platform = if cfg!(windows) { Platform::Windows } else { Platform::Linux };
        self.work(move || Done::Simulated(create(&project, platform, &file, &Options::default()).map(drop), file, dir))
    }
    /// `null` tant que le travail n'est pas fini.
    fn finished(&mut self) -> Reply {
        let Some(job) = &self.job else { return Ok(json!({})) };
        let done = match job.try_recv() {
            Ok(done) => done,
            Err(std::sync::mpsc::TryRecvError::Empty) => return Ok(Value::Null),
            Err(_) => {
                self.job = None;
                return Err("internal error".into());
            }
        };
        self.job = None;
        let cannot = || Err(tr!("Can't run the patcher.").to_string());
        match done {
            Done::Created(all, error, base) => {
                let linux = all.iter().any(|c| c.path == base);
                self.journal.splice(0..0, all);
                if let Some(e) = error {
                    return Err(e);
                }
                let dir = paths::parent(&base);
                let exe = paths::appended(&base, ".exe");
                let started = || if linux { run(&base, &[], &dir) } else { run(Path::new("wine"), &[exe.as_os_str()], &dir) };
                if self.settings.run_after && !started() {
                    return cannot();
                }
            }
            Done::Simulated(result, file, dir) => {
                result?;
                let arguments = ["/simulate".as_ref(), "/mute".as_ref(), "/startupworkdir".as_ref(), dir.as_os_str()];
                if !run(&file, &arguments, &dir) {
                    return cannot();
                }
            }
            Done::Exported(result) => return Ok(json!({"folder": paths::text(&result?)})),
        }
        Ok(json!({}))
    }

    // ------------------------------------------------ modules

    fn draft(&mut self) -> Result<&mut Module, String> {
        self.draft.as_mut().map(|d| &mut d.1).ok_or("no module".into())
    }
    fn open_draft(&mut self, row: usize) -> Reply {
        let p = &self.document.project;
        let mut m = p.modules.get(row).ok_or("no module")?.clone();
        prepare(&mut m);
        let mut out = json!({
            "module": light_module(&m), "title": tr!(m.title()), "targets": targets(&p.modules), "variables": folders(&p.modules),
        });
        if let Module::Event(e) = &m {
            let count = p.modules.len();
            let name = |i: usize| {
                let about = description(p, i);
                format!("{}  {}  {}", i + 1, tr!(p.modules[i].title()), about.split_whitespace().collect::<Vec<_>>().join(" "))
            };
            let mut all: Vec<Value> = (0..count).filter(|&i| i != row).map(|i| json!({"at": i, "name": name(i)})).collect();
            all.push(json!({"at": count, "name": tr!("the end of the patch")}));
            let to = if e.stop { (row + 1).min(count) } else { event_destination(e, row, count) };
            out["places"] = all.into();
            out["to"] = if to == row { count } else { to }.into()
        }
        self.draft = Some((row, m));
        Ok(out)
    }
    fn check_draft(&mut self, i: &Input) -> Reply {
        let (row, draft) = self.draft.as_ref().ok_or("no module")?;
        let (row, mut m) = (*row, filled(draft, &i.0["module"]));
        if let Module::Event(e) = &mut m
            && !e.stop
        {
            set_jump(e, row, i.index("to"))
        }
        let m = match check_module(m) {
            Check::Bad(e) => return Err(e),
            Check::Ask(text, _) if !i.on("sure") => return Ok(json!({"ask": text})),
            Check::Ask(_, m) | Check::Done(m) => m,
        };
        self.draft = None;
        if let Some(at) = self.modules().get_mut(row) {
            *at = m
        }
        self.changed("");
        Ok(json!({}))
    }
    fn offsets(&mut self) -> Result<&mut OffsetPatch, String> {
        match self.draft()? {
            Module::OffsetPatch(m) => Ok(m),
            _ => Err("no offsets".into()),
        }
    }
    fn load_folder(&mut self, dir: &Path) -> Reply {
        let (files, empty, _) = scan_folder(dir);
        let mut found = vec![];
        for p in files {
            // un dossier incomplet passerait inaperçu
            found.push(FolderFile { path: paths::relative_to(&p, dir), data: load(&p)?, executable: is_executable(&p) })
        }
        let draft = self.draft()?;
        if let Module::AttachedFolder(m) = draft {
            m.files = found;
            m.empty_folders = empty.iter().map(|p| paths::relative_to(p, dir)).collect()
        }
        Ok(json!({"module": light_module(draft), "name": paths::file_name(dir)}))
    }

    // ------------------------------------------------ outils des formulaires

    fn compare_offsets(&mut self, i: &Input) -> Reply {
        let (a, b) = (load(&i.path("original"))?, load(&i.path("patched"))?);
        let mode = AddrMode::from_index(i.index("mode"));
        if mode != AddrMode::File && Image::parse(&b).is_none() {
            return Err(tr!("Not a PE or ELF file: use the File Offset mode.").into());
        }
        let (rows, skipped) = compare_files(&a, &b, mode);
        if rows.len() > 2_000_000 {
            return Err(tr!("These files are too different.").into());
        }
        if rows.is_empty() && skipped == 0 && a.len() == b.len() {
            return Err(tr!("The files are identical.").into());
        }
        self.offsets()?.entries = rows;
        let note = tr!("%1 difference(s) have no address in this mode and were skipped.\nUse the File Offset mode.", skipped);
        Ok(json!({
            "oldSize": hex(a.len() as u64), "newSize": if a.len() == b.len() { String::new() } else { hex(b.len() as u64) },
            "crc": hex(crc32(&a).into()), "name": paths::file_name(&i.path("original")), "note": if skipped > 0 { &note } else { "" },
        }))
    }
    fn compare_patterns(&self, i: &Input) -> Reply {
        let (a, b) = (load(&i.path("original"))?, load(&i.path("patched"))?);
        let s = &self.settings;
        let on = s.compare_rules;
        let rules = Rules {
            min_length: s.compare_length,
            memory: on && s.compare_memory,
            calls: on && s.compare_calls,
            conditional: on && s.compare_conditional,
        };
        let (entries, notes) = generate_patterns(&a, &b, &rules)?;
        let mut text = tr!("COMPARISON DONE!\n%1 pattern(s) added.", entries.len());
        if !notes.is_empty() {
            text += "\n\n";
            text += &notes[..notes.len().min(20)].join("\n")
        }
        Ok(json!({"entries": entries.to_json(), "name": paths::file_name(&i.path("original")), "note": text}))
    }
    fn occurrences(&mut self, i: &Input) -> Reply {
        let p = Pattern::parse(i.text("pattern")).filter(|p| p.fixed() > 0).ok_or(tr!("Invalid pattern!"))?;
        let d = load(&i.path("file"))?;
        self.settings.occurrence_file = i.text("file").into();
        self.save_settings();
        let hits = find_pattern(&d, &p, 0);
        let image = Image::parse(&d);
        let line = |&hit: &usize| {
            let va = image.as_ref().and_then(|im| im.to_address(hit as u64, AddrMode::Va)).map_or(String::new(), hex);
            let context = Pattern(d[hit..d.len().min(hit + 16)].iter().map(|b| Some(*b)).collect());
            json!([hex(hit as u64), va, context.to_string()])
        };
        let status = if hits.is_empty() { tr!("nothing found!").into() } else { tr!("found %1 match(es)", hits.len()) };
        Ok(json!({"rows": hits.iter().take(5000).map(line).collect::<Vec<_>>(), "status": status}))
    }
    fn try_texts(&self, i: &Input) -> Reply {
        let mut f = TextFile::decode(&load(&i.path("file"))?);
        let mut entries: Vec<TextEntry> = vec![];
        entries.set_json(&i.0["entries"]);
        let line = |(i, e): (usize, &TextEntry)| {
            let result = apply_text(&mut f.text, e).map_or_else(|error| error, |n| tr!("%1 match(es)", n));
            format!("#{}: {result}", i + 1)
        };
        let out: Vec<String> = entries.iter().enumerate().map(line).collect();
        Ok(json!({"text": if out.is_empty() { tr!("nothing found!").into() } else { out.join("\n") }}))
    }

    // ------------------------------------------------ icône, musique, images

    fn set_music(&mut self, p: &Path) -> Reply {
        let missing = || format!("{}{}", tr!("Can not find music file!\n"), p.display());
        let data = payload::read_file(p).ok_or_else(missing)?;
        if rustine_music::Music::new(&data).is_none() {
            return Err(tr!("This file is not a supported module (*.xm, *.mod, *.s3m).").into());
        }
        self.settings.remember_dir("music", p);
        self.save_settings();
        let info = &mut self.document.project.info;
        (info.music, info.music_path) = (data, paths::text(p));
        self.changed("");
        Ok(Value::Null)
    }
    fn step_music(&mut self, by: i32) -> Reply {
        let current = PathBuf::from(&self.document.project.info.music_path);
        let known = (!current.as_os_str().is_empty()).then(|| paths::parent(&current));
        let Some(dir) = known.or(self.settings.dir("music").cloned()) else { return Ok(Value::Null) };
        let tracker = |p: &PathBuf| p.extension().is_some_and(|x| ["xm", "mod", "s3m"].iter().any(|t| x.eq_ignore_ascii_case(t)));
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(tracker).collect();
        files.sort_by_key(|p| paths::file_name(p).to_lowercase());
        if files.is_empty() {
            return Ok(Value::Null);
        }
        let at = files.iter().position(|p| p.file_name() == current.file_name());
        let to = at.map_or(0, |i| (i as i32 + by).rem_euclid(files.len() as i32) as usize);
        let playing = self.player.playing();
        self.set_music(&files[to])?;
        if playing {
            self.player.play()
        }
        Ok(Value::Null)
    }
    fn set_image(&mut self, p: &Path, logo: bool) -> Reply {
        let image = payload::read_file(p).and_then(|d| icon::load_image(&d)).ok_or(tr!("This picture can't be read."))?;
        let most = if logo { (512, 512) } else { (1000, 750) }; // au-delà, du poids pour rien
        let image = if image.width() > most.0 || image.height() > most.1 {
            image::DynamicImage::from(image).resize(most.0, most.1, image::imageops::FilterType::Triangle).into_rgba8()
        } else {
            image
        };
        let (w, h) = (image.width() as i32, image.height() as i32);
        let px = image.pixels().map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]])).collect();
        let packed = pack_image(&Pixels { w, h, px });
        let mut skin = self.skin().clone();
        if logo {
            let b = &skin.logo; // le bloc prend la forme de l'image
            let k = (f64::from(b.w) / f64::from(w)).min(f64::from(b.h) / f64::from(h));
            let (fw, fh) = ((f64::from(w) * k).round() as i32, (f64::from(h) * k).round() as i32);
            skin.logo = block(b.x + (b.w - fw) / 2, b.y + (b.h - fh) / 2, fw, fh);
            skin.logo_image = packed
        } else {
            skin.background = packed
        }
        self.set_skin(skin, "");
        if logo {
            self.look.select(Some(LOGO))
        }
        Ok(Value::Null)
    }

    // ------------------------------------------------ apparence

    fn look_state(&self) -> Value {
        let s = &self.document.project.info.skin;
        let images = [&s.background, &s.logo_image, &s.glyphs, &s.image_a, &s.image_b];
        let bytes = images.iter().map(|i| i.len()).sum::<usize>() + s.extra_layers.iter().map(|l| l.pixels.len()).sum::<usize>();
        let layers: Vec<Value> = (s.order.iter().rev().map(|&l| Layer::from(l)).filter(|&l| present(s, l)))
            .map(|l| {
                let b = s.area(l);
                json!({"id": l, "name": layer_name(s, l), "visible": !b.hidden, "locked": s.locked(l), "fixed": l == INFO || l == BUTTONS})
            })
            .collect();
        let selected = self.look.selected.map(|l| {
            let b = s.area(l);
            json!({"id": l, "name": layer_name(s, l), "area": [b.x, b.y, b.w, b.h], "locked": s.locked(l)})
        });
        json!({
            "skin": light_skin(s), "kb": bytes.div_ceil(1024), "background": !s.background.is_empty(), "logo": !s.logo_image.is_empty(),
            "font": !s.glyphs.is_empty(), "layers": layers, "selected": selected, "canDuplicate": free_copy(s).is_some(),
            "canArrange": self.look.can_arrange(s), "picking": self.look.pick.is_some(),
        })
    }
    fn after(&mut self, a: After) -> Reply {
        Ok(match a {
            After::Nothing => json!({}),
            After::Changed => {
                self.skin().normalize();
                self.changed("");
                json!({"changed": true})
            }
            After::Edit(field) => json!({"edit": field}),
        })
    }
    /// L'apparence avec les calques du dialogue : nom, visible, verrouillé, ordre.
    fn layered(&self, i: &Input) -> Skin {
        let mut s = self.document.project.info.skin.clone();
        for l in i.0["layers"].as_array().into_iter().flatten() {
            let id = l["id"].as_u64().unwrap_or(99) as Layer;
            if id >= s.layer_count() {
                continue;
            }
            s.area_mut(id).hidden = l["visible"] == false;
            s.locks = if l["locked"] == true { s.locks | layer_bit(id) } else { s.locks & !layer_bit(id) };
            let name = l["name"].as_str().unwrap_or("");
            if name != layer_name(&s, id) {
                let count = s.layer_count();
                s.layer_names.resize(count, String::new());
                s.layer_names[id] = name.chars().take(64).collect()
            }
        }
        // Du premier plan au fond ; un calque absent de la liste garde sa place.
        let wanted: Vec<u8> = i.0["layers"].as_array().into_iter().flatten().rev().filter_map(|l| Some(l["id"].as_u64()? as u8)).collect();
        let mut next = wanted.iter().copied();
        for o in s.order.iter_mut().filter(|o| wanted.contains(o)) {
            *o = next.next().unwrap_or(*o)
        }
        s
    }

    // ------------------------------------------------ galerie et polices

    fn skin_of(&self, key: &str) -> Result<Skin, String> {
        match key.strip_prefix("preset:") {
            Some(id) => {
                let i = PRESET_IDS.iter().position(|n| n.to_string() == id).ok_or("no preset")?;
                Ok(self.document.project.info.skin.with_preset(i))
            }
            None => read_skin(Path::new(key)),
        }
    }
    fn gallery(&self) -> Value {
        let presets = PRESET_NAMES.iter().zip(PRESET_IDS).map(|(n, id)| (format!("preset:{id}"), n.to_string()));
        let mine = skin_files(&self.folders.skins());
        let mine = mine.iter().map(|p| (paths::text(p), p.file_stem().unwrap_or_default().to_string_lossy().into_owned()));
        let card = |(key, name): (String, String)| {
            let modern = self.skin_of(&key).ok()?.modern;
            Some(json!({"key": key, "name": name, "modern": modern}))
        };
        presets.chain(mine).filter_map(card).collect()
    }
    fn import_skin(&self, p: &Path) -> Reply {
        let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let folder = self.folders.skins();
        let place = |n: usize| folder.join(if n == 1 { format!("{name}.rustineskin") } else { format!("{name} ({n}).rustineskin") });
        let to = (1..).map(place).find(|p| !p.exists()).ok_or("no name")?;
        write_skin(&to, &read_skin(p)?)?;
        Ok(json!({"key": paths::text(&to)}))
    }
    fn rename_skin(&mut self, old: &str, name: &str) -> Reply {
        let name = name.trim();
        if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
            return Err(tr!("Invalid name.").into());
        }
        let to = self.folders.skins().join(format!("{name}.rustineskin"));
        if to == Path::new(old) {
            return Ok(json!({"key": old}));
        }
        if to.exists() {
            return Err(tr!("A skin already has this name.").into());
        }
        std::fs::rename(old, &to).map_err(|e| e.to_string())?;
        let new = paths::text(&to);
        if let Some(k) = self.settings.favorites.iter_mut().find(|k| **k == old) {
            *k = new.clone()
        }
        if let Some(tag) = self.settings.categories.remove(old) {
            self.settings.categories.insert(new.clone(), tag);
        }
        self.save_settings();
        Ok(json!({"key": new}))
    }
    fn installed(&mut self) -> &Installed {
        self.fonts.get_or_insert_with(Installed::load)
    }
    fn bake(&mut self, i: &Input) -> Reply {
        let mut s = self.skin().clone();
        (s.font_size, s.font_weight) = (i.int("size") as u32, i.int("weight") as u32);
        let file = i.text("file");
        let name = if file.is_empty() { self.installed().bake(i.text("family"), &mut s) } else { bake_file(Path::new(file), &mut s) };
        self.baked = name.is_some().then_some(s);
        Ok(json!({"name": name}))
    }

    // ------------------------------------------------ commandes

    fn call(&mut self, name: &str, i: &Input) -> Reply {
        let nothing = Ok(Value::Null);
        match name {
            "state" => return Ok(self.state()),
            "fixed" => {
                let places: Vec<Value> = KNOWN_PLACES.iter().map(|(w, l)| json!([w, l])).collect();
                let versions: Vec<Value> = WINDOWS_VERSIONS.iter().map(|(n, b)| json!([n, b])).collect();
                return Ok(json!({
                    "version": env!("CARGO_PKG_VERSION"), "presets": PRESET_NAMES, "effects": EFFECT_NAMES, "modules": MODULE_TITLES,
                    "folders": KNOWN_FOLDER_NAMES, "places": places, "versions": versions, "linux": stub(Platform::Linux).is_some(),
                    "windows": stub(Platform::Windows).is_some(), "skins": paths::text(&self.folders.skins()),
                    "layout": paths::text(&self.folders.config.join("window.ini")),
                }));
            }
            "texts" => {
                let table = i18n::TEXTS.iter().filter(|_| self.settings.french).map(|(en, fr)| (en.to_string(), Value::from(*fr)));
                return Ok(table.collect::<Map<_, _>>().into());
            }

            // réglages
            "settings" => return serde_json::to_value(&self.settings).map_err(|e| e.to_string()),
            "settings/set" => {
                let mut v = serde_json::to_value(&self.settings).map_err(|e| e.to_string())?;
                if let (Some(all), Some(new)) = (v.as_object_mut(), i.0.as_object()) {
                    all.extend(new.clone())
                }
                self.settings = serde_json::from_value(v).map_err(|e| e.to_string())?;
                use_language(self.settings.french);
                self.save_settings();
                self.inspect()
            }
            "settings/dir" => {
                let p = i.path("path");
                let dir = if p.is_dir() { p } else { paths::parent(&p) };
                self.settings.dirs.insert(i.text("key").into(), dir);
                self.save_settings()
            }
            "dir" => return Ok(json!({"path": self.settings.dir(i.text("key")).map(|p| paths::text(p))})),

            // projet
            "new" => self.set_project(blank(&self.settings), None, false),
            "template" => {
                let mut p = blank(&self.settings);
                p.info.skin = Skin::preset(i.index("index").min(PRESET_NAMES.len() - 1));
                p.info.application = tr!("My application").into();
                p.info.caption = tr!("Update 1.0").into();
                p.info.release_info = format!("{}\n\n• ", tr!("What's new"));
                self.set_project(p, None, true)
            }
            "open" => {
                let p = std::path::absolute(i.path("path")).unwrap_or(i.path("path"));
                let project = read_project(&p)?;
                self.settings.remember_dir("projects", &p);
                self.settings.add_recent(&p);
                self.save_settings();
                self.set_project(project, Some(p), false)
            }
            "save" => {
                let chosen = i.path("path");
                let p = if i.text("path").is_empty() { self.document.path.clone().ok_or("no path")? } else { chosen };
                self.document.save(&p, &self.folders)?;
                self.settings.add_recent(&self.document.path.clone().unwrap_or(p));
                self.save_settings();
                self.document.update_recovery(&self.folders)
            }
            "save/name" => {
                let clean = |c: char| if c.is_alphanumeric() || " _.-".contains(c) { c } else { '_' };
                let app = self.document.project.info.application.split_whitespace().collect::<Vec<_>>().join(" ");
                let app: String = app.chars().map(clean).collect();
                let fresh = format!("{}.rustine", if app.is_empty() { "project" } else { &app });
                return Ok(json!({"name": self.document.path.as_ref().map_or(fresh, |p| paths::file_name(p))}));
            }
            "undo" | "redo" => {
                if if name == "undo" { self.document.undo() } else { self.document.redo() } {
                    self.refresh()
                }
            }
            "gesture" => self.document.end_gesture(),
            "recovery" => return Ok(json!({"found": read_project(&self.folders.recovery()).is_ok()})),
            "recovery/restore" => {
                let p = read_project(&self.folders.recovery())?;
                self.set_project(p, None, true)
            }
            "recovery/discard" => drop(std::fs::remove_file(self.folders.recovery())),
            "recovery/update" => self.document.update_recovery(&self.folders),
            "versions" => {
                let all = self.document.path.as_ref().map_or(vec![], |p| versions(&self.folders.versions(p)));
                let line = |(p, t): (PathBuf, std::time::SystemTime)| {
                    let (y, m, d, clock) = time::of(t);
                    let kb = p.metadata().map_or(0, |m| m.len()).div_ceil(1024);
                    json!({"path": paths::text(&p), "date": format!("{y}-{m:02}-{d:02} {clock}"), "kb": kb})
                };
                return Ok(all.into_iter().map(line).collect());
            }
            "versions/restore" => {
                self.document.project = read_project(&i.path("path"))?;
                self.changed("");
            }
            "info/set" => {
                let info = &mut self.document.project.info;
                for (key, v) in [("admin", &mut info.admin), ("loader", &mut info.loader)] {
                    v.set_json(&i.0[key])
                }
                self.changed("");
            }

            // fabrication
            "create/review" => return Ok(json!({"errors": self.review.errors, "warnings": self.review.warnings})),
            "simulate/review" => {
                let r = review(&self.document.project, !cfg!(windows), cfg!(windows));
                return Ok(json!({"errors": r.errors}));
            }
            "create/plan" => {
                let (_, all) = self.outputs(&i.path("path"));
                if let Some((_, p)) = all.iter().find(|o| o.1.is_dir()) {
                    return Err(format!("{}{}", p.display(), tr!(" is a folder.")));
                }
                let old: Vec<String> = all.iter().filter(|o| o.1.exists()).map(|o| paths::text(&o.1)).collect();
                return Ok(json!({"old": old}));
            }
            "create" => return self.create(&i.path("path")),
            "simulate" => return self.simulate(i.path("path")),
            "presets/export" => {
                let parent = i.path("path");
                return self.work(move || Done::Exported(export_preset_images(&parent)));
            }
            "job" => return self.finished(),
            "manual" => {
                let language = if i18n::french() { "lang=\"fr\"" } else { "lang=\"en\"" };
                let page = include_str!("../../../docs/manual.html").replacen("lang=\"en\"", language, 1);
                let to = self.folders.data.join("manual.html");
                let written = std::fs::create_dir_all(&self.folders.data).and_then(|()| std::fs::write(&to, page));
                written.map_err(|e| e.to_string())?;
                return Ok(json!({"path": paths::text(&to)}));
            }

            // modules
            "module/new" => {
                let m = Module::new(i.index("index")).ok_or("no module")?;
                return self.insert(i.index("row"), m);
            }
            "module/paste" => {
                let Some(m) = module_from_json(i.text("text").as_bytes()) else { return Ok(json!({})) };
                return self.insert(i.index("row"), m);
            }
            "module/copy" => return Ok(json!({"text": self.modules().get(i.index("row")).map(module_to_json)})),
            "module/remove" => {
                let row = i.index("row");
                if row < self.modules().len() {
                    reorder(self.modules(), |all, origin| {
                        all.remove(row);
                        origin.remove(row);
                    });
                    self.changed("");
                }
            }
            "module/move" => {
                let (from, to, count) = (i.index("from"), i.index("to"), self.modules().len());
                if from < count && to < count && from != to {
                    reorder(self.modules(), |all, origin| {
                        let m = all.remove(from);
                        all.insert(to, m);
                        let o = origin.remove(from);
                        origin.insert(to, o)
                    });
                    self.changed("");
                }
            }
            "module/clear" => {
                self.modules().clear();
                self.changed("");
            }
            "module/attach" => {
                let mut failed = vec![];
                for p in i.paths("files") {
                    match load(&p) {
                        Ok(data) => {
                            let mut a = AttachedFile { path: paths::file_name(&p), data, ..Default::default() };
                            a.attributes.executable = is_executable(&p);
                            self.modules().push(a.into())
                        }
                        Err(e) => failed.push(e),
                    }
                }
                self.changed("");
                if !failed.is_empty() {
                    return Err(failed.join("\n"));
                }
            }

            // formulaire ouvert
            "draft/open" => return self.open_draft(i.index("row")),
            "draft/check" => return self.check_draft(i),
            "draft/close" => self.draft = None,
            "draft/load" => {
                let p = i.path("path");
                let data = load(&p)?;
                let bytes = data.len();
                if let Module::AttachedFile(m) = self.draft()? {
                    m.data = data
                }
                return Ok(json!({"bytes": bytes, "name": paths::file_name(&p)}));
            }
            "draft/export" => {
                if let Module::AttachedFile(m) = self.draft()?
                    && !payload::write_file(&i.path("path"), &m.data)
                {
                    return Err(tr!("Can't write file to disk!").into());
                }
            }
            "folder/size" => return Ok(json!({"mb": scan_folder(&i.path("path")).2 >> 20})),
            "draft/folder" => return self.load_folder(&i.path("path")),
            "draft/folder/remove" => {
                let mut rows = i.rows("rows");
                rows.sort_unstable();
                let draft = self.draft()?;
                if let Module::AttachedFolder(m) = draft {
                    let count = m.files.len();
                    for r in rows.into_iter().rev() {
                        if r < count {
                            m.files.remove(r);
                        } else if r - count < m.empty_folders.len() {
                            m.empty_folders.remove(r - count);
                        }
                    }
                }
                return Ok(json!({"module": light_module(draft)}));
            }
            "offsets/put" => {
                let byte = |key| u8::try_from(i.hex(key)).map_err(|_| tr!("Enter one byte (00 - FF). Use 'Import Hexpattern' for more."));
                let e = OffsetEntry { offset: i.hex("offset"), old_byte: byte("old")?, new_byte: byte("new")? };
                let all = &mut self.offsets()?.entries;
                match i.0["row"].as_u64() {
                    None => all.push(e),
                    Some(r) => *all.get_mut(r as usize).ok_or(tr!("Select an item from table!"))? = e,
                }
            }
            "offsets/remove" => {
                let rows: std::collections::HashSet<usize> = i.rows("rows").into_iter().collect();
                let mut at = 0..;
                self.offsets()?.entries.retain(|_| !rows.contains(&at.next().unwrap_or(0)))
            }
            "offsets/clear" => self.offsets()?.entries.clear(),
            "offsets/swap" => {
                let all = &mut self.offsets()?.entries;
                if i.index("a") < all.len() && i.index("b") < all.len() {
                    all.swap(i.index("a"), i.index("b"))
                }
            }
            "offsets/compare" => return self.compare_offsets(i),
            "offsets/import" => {
                let more = hex_differences(i.text("old"), i.text("new"), i.hex("offset"))?;
                self.offsets()?.entries.extend(more)
            }

            // outils
            "entry/check" => return check_entry(i.text("kind"), &i.0["entry"]),
            "pattern" => return Ok(json!({"length": Pattern::parse(i.text("text")).map(|p| p.len())})),
            "hex" => {
                let t = i.text("text");
                let bytes: Vec<u8> =
                    if i.on("unicode") { t.encode_utf16().flat_map(u16::to_le_bytes).collect() } else { t.bytes().collect() };
                return Ok(json!({"text": Pattern(bytes.into_iter().map(Some).collect()).to_string()}));
            }
            "occurrences" => return self.occurrences(i),
            "text/try" => return self.try_texts(i),
            "text/read" => return Ok(json!({"text": TextFile::decode(&load(&i.path("path"))?).text})),
            "file/sums" => {
                let d = load(&i.path("path"))?;
                return Ok(json!({"size": hex(d.len() as u64), "crc": hex(crc32(&d).into()), "md5": md5(&d)}));
            }
            "compare/patterns" => return self.compare_patterns(i),
            "compare/loader" => {
                let (a, b) = (load(&i.path("original"))?, load(&i.path("patched"))?);
                let (entries, skipped) = loader_differences(&a, &b, i.text("library").trim())?;
                let note = tr!("%1 difference(s) are not loaded in memory and were skipped.", skipped);
                return Ok(json!({"entries": entries.to_json(), "note": if skipped > 0 { &note } else { "" }}));
            }
            "destination" => {
                let to = Destination::from_index(i.index("to"));
                let known = KnownFolder::from_index(i.index("known"));
                return Ok(json!({"text": destination_text(i.text("path"), to, i.text("base"), known)}));
            }

            // icône, musique, images
            "icon" => {
                let p = i.path("path");
                let info = &mut self.document.project.info;
                if i.text("path").is_empty() {
                    info.icon.clear();
                    info.icon_path.clear()
                } else {
                    let wrong = || format!("{}{}", tr!("This file is not a supported image.\n"), p.display());
                    info.icon = icon::from_file(&p).ok_or_else(wrong)?;
                    info.icon_path = paths::text(&p)
                }
                self.changed("");
            }
            "music" if i.text("path").is_empty() => {
                self.document.project.info.music.clear();
                self.changed("");
            }
            "music" => return self.set_music(&i.path("path")),
            "music/step" => return self.step_music(i.int("by")),
            "player" => {
                match i.text("act") {
                    "play" => self.player.play(),
                    "pause" => self.player.pause(),
                    "stop" => self.player.stop(),
                    "seek" => self.player.seek(i.int("to").max(0) as usize),
                    _ => {}
                }
                self.player.update(self.settings.volume);
                return Ok(self.player.status());
            }
            "image" => return self.set_image(&i.path("path"), i.on("logo")),
            "image/remove" => {
                let s = self.skin();
                if i.on("logo") { &mut s.logo_image } else { &mut s.background }.clear();
                self.changed("");
            }
            "png" => {
                let shot = self.look.snapshot(&self.document.project.info.skin);
                let rgb = shot.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]).collect();
                let image = image::RgbImage::from_raw(shot.w as u32, shot.h as u32, rgb).ok_or("no image")?;
                image.save_with_format(i.path("path"), image::ImageFormat::Png).map_err(|e| e.to_string())?
            }

            // apparence
            "look" => return Ok(self.look_state()),
            "look/set" => {
                let s = patched(self.skin(), &i.0["skin"]);
                self.set_skin(s, i.text("key"))
            }
            "look/size" => {
                let s = self.skin().resized(i.int("w"), i.int("h"));
                self.set_skin(s, "size")
            }
            "look/area" => {
                if let Some(l) = self.look.selected {
                    let mut s = self.skin().clone();
                    let b = s.area_mut(l);
                    let v = i.int("value");
                    match i.int("part") {
                        0 => b.x = v,
                        1 => b.y = v,
                        2 => b.w = v,
                        _ => b.h = v,
                    }
                    self.set_skin(s, &format!("place{l}{}", i.int("part")))
                }
            }
            "look/lock" => {
                if let Some(l) = self.look.selected {
                    self.skin().locks ^= layer_bit(l);
                    self.changed("");
                }
            }
            "look/preset" => {
                let s = self.skin().with_preset(i.index("index"));
                self.set_skin(s, "")
            }
            "look/default-font" => {
                let mut s = self.skin().clone();
                s.glyphs.clear();
                s.font_name.clear();
                (s.font_size, s.font_weight) = (13, 400);
                self.set_skin(s, "")
            }
            "look/duplicate" => {
                if self.look.duplicate(&mut self.document.project.info.skin) {
                    self.changed("");
                }
            }
            "look/arrange" => {
                let mut s = self.skin().clone();
                self.look.arrange(&mut s, i.on("horizontal"), i.index("mode"))?;
                self.set_skin(s, "")
            }
            "look/layers" => {
                let s = self.layered(i);
                self.set_skin(s, "");
                let s = &self.document.project.info.skin;
                let l = Some(i.index("selected")).filter(|&l| present(s, l) && !s.area(l).hidden);
                self.look.select(l)
            }
            "look/select" => {
                let s = &self.document.project.info.skin;
                let l = Some(i.index("layer")).filter(|&l| present(s, l));
                self.look.select(l)
            }
            "look/pick" => self.look.pick = Some(i.index("color").min(5)),
            "look/press" => {
                let a = self.look.press(&mut self.document.project.info.skin, i.point(), i.on("add"));
                return self.after(a);
            }
            "look/move" => {
                let grid = self.settings.grid;
                let info = &mut self.document.project.info;
                let moved = self.look.moved(&mut info.skin, i.point(), i.on("snap"), grid);
                if moved {
                    self.look.rebuild(info)
                }
                return Ok(json!({"moved": moved, "cursor": self.look.cursor(&info.skin, i.point())}));
            }
            "look/release" => {
                let a = self.look.release(&self.document.project.info.skin);
                return self.after(a);
            }
            "look/escape" => {
                if self.look.escape(&mut self.document.project.info.skin) {
                    self.look.rebuild(&mut self.document.project.info)
                }
            }
            "look/nudge" => {
                let mut s = self.skin().clone();
                if let Some(l) = self.look.movable(&s) {
                    let b = s.area_mut(l);
                    (b.x, b.y) = (b.x + i.int("x"), b.y + i.int("y"));
                    self.set_skin(s, "arrows")
                }
            }
            "look/hide" => {
                let mut s = self.skin().clone();
                if let Some(l) = self.look.movable(&s) {
                    if is_copy(l) {
                        s.pixels_mut(l).clear();
                        if let Some(n) = s.layer_names.get_mut(l) {
                            n.clear()
                        }
                    }
                    s.area_mut(l).hidden = true;
                    self.set_skin(s, "")
                }
            }
            "look/decor" => {
                let hover = i.0["x"].is_number().then(|| i.point());
                return Ok(self.look.decorations(&mut self.document.project.info, hover));
            }
            "look/field" => return Ok(self.look.field(i.index("index"), &mut self.document.project.info)),
            "look/fields" => return Ok(json!({"count": self.look.field_count()})),
            "look/text" => {
                let field = TEXTS.get(i.index("kind")).ok_or("no text")?;
                *field.of(&mut self.document.project.info) = i.text("text").into();
                self.changed("");
            }
            "today" => return Ok(json!({"text": blank(&self.settings).info.date})),

            // skins et polices
            "skins" => {
                let line = |p: PathBuf| json!({"path": paths::text(&p), "name": p.file_stem().unwrap_or_default().to_string_lossy()});
                return Ok(skin_files(&self.folders.skins()).into_iter().map(line).collect());
            }
            "skin/open" => {
                let s = read_skin(&i.path("path"))?;
                self.set_skin(s, "")
            }
            "skin/save" => write_skin(&i.path("path"), &self.document.project.info.skin)?,
            "gallery" => return Ok(self.gallery()),
            "gallery/apply" => {
                let s = self.skin_of(i.text("key"))?;
                self.set_skin(s, "")
            }
            "gallery/import" => return self.import_skin(&i.path("path")),
            "gallery/rename" => return self.rename_skin(i.text("key"), i.text("name")),
            "fonts" => {
                let current = self.skin().font_name.clone();
                let files: Vec<&PathBuf> = self.settings.fonts.iter().filter(|f| f.is_file()).collect();
                let file = files.iter().find(|f| !current.is_empty() && family_of(f).as_ref() == Some(&current)).map(|f| paths::text(f));
                let files: Vec<String> = files.into_iter().map(|f| paths::text(f)).collect();
                return Ok(json!({"files": files, "file": file, "family": current, "families": self.installed().families}));
            }
            "font/bake" => return self.bake(i),
            "font/apply" => {
                let s = self.baked.take().ok_or(tr!("Choose a font with Latin characters."))?;
                self.settings.fonts = i.paths("files");
                self.save_settings();
                self.set_skin(s, "")
            }

            // essai de la fenêtre
            "demo" => self.demo = Some(Preview::new(&light(&mut self.document.project.info))),
            "demo/set" => {
                const ALL: [Option<Language>; 5] =
                    [None, Some(Language::English), Some(Language::French), Some(Language::German), Some(Language::Spanish)];
                if let Some(d) = &mut self.demo {
                    d.set_language(ALL.get(i.index("language")).copied().flatten());
                    d.disable_buttons(i.on("disabled"))
                }
            }
            "demo/pointer" => {
                let event = [Pointer::Move, Pointer::Press, Pointer::Release][i.index("event").min(2)];
                let stay = self.demo.as_mut().is_some_and(|d| d.interact(i.int("x"), i.int("y"), event));
                return Ok(json!({"stay": stay}));
            }
            "demo/close" => self.demo = None,
            _ => return Err(format!("unknown command: {name}")),
        }
        nothing
    }
    fn insert(&mut self, row: usize, m: Module) -> Reply {
        let at = row.checked_add(1).map_or(0, |r| r.min(self.modules().len()));
        reorder(self.modules(), |all, origin| {
            all.insert(at, m);
            origin.insert(at, None)
        });
        self.changed("");
        Ok(json!({"row": at}))
    }

    // ------------------------------------------------ images

    /// Remplit `pixels` (0xAARRGGBB) et rend la taille.
    fn image(&mut self, name: &str, i: &Input) -> Option<(i32, i32)> {
        let time = i.0["time"].as_f64().unwrap_or(0.0);
        let opaque = |px: &[u32]| px.iter().map(|c| c | 0xFF00_0000).collect::<Vec<u32>>();
        let fitted = |mut p: Preview, time: f64, w: i32, h: i32| {
            let size = p.size();
            let px = opaque(p.frame(time));
            let k = (f64::from(w) / f64::from(size.0)).min(f64::from(h) / f64::from(size.1));
            if w == 0 || k >= 1.0 {
                return Pixels { w: size.0, h: size.1, px };
            }
            let to = |v: i32| ((f64::from(v) * k).round() as i32).max(1);
            scaled(&Pixels { w: size.0, h: size.1, px }, to(size.0), to(size.1))
        };
        let (w, h) = (i.int("w"), i.int("h"));
        let p = match name {
            "frame" => {
                let size = self.look.draw(time);
                self.pixels.clone_from(&self.look.frame);
                return Some(size);
            }
            "preset" => {
                self.follow_texts();
                let p = self.presets.get_mut(i.index("index"))?;
                let size = p.size();
                let px = opaque(p.frame(time));
                let k = (f64::from(w) / f64::from(size.0)).min(f64::from(h) / f64::from(size.1));
                let to = |v: i32| ((f64::from(v) * k).round() as i32).max(1);
                scaled(&Pixels { w: size.0, h: size.1, px }, to(size.0), to(size.1))
            }
            "sample" | "card" => {
                let mut info = light(&mut self.document.project.info);
                if name == "card" {
                    info.skin = self.skin_of(i.text("key")).ok()?;
                    info.skin.normalize()
                } else if i.on("font") {
                    info.skin = self.baked.clone()?;
                    if info.application.is_empty() {
                        info.application = "Rustine".into()
                    }
                    if info.release_info.is_empty() {
                        info.release_info = "Aa Bb Cc   Éé Àà Ññ Üü   0123456789".into()
                    }
                } else if i.0["layers"].is_array() {
                    info.skin = self.layered(i);
                    info.skin.normalize()
                } else {
                    info.skin = patched(&info.skin, &i.0["skin"])
                }
                let mut p = Preview::new(&info);
                if i.on("progress") {
                    p.show_progress(0.62)
                }
                fitted(p, 1.0, w, h)
            }
            "demo" => {
                let d = self.demo.as_mut()?;
                let size = d.size();
                Pixels { w: size.0, h: size.1, px: opaque(d.frame(time)) }
            }
            "icon" => {
                let image = icon::ico_image(&self.document.project.info.icon, w as u32)?;
                let px = image.pixels().map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]])).collect();
                Pixels { w: image.width() as i32, h: image.height() as i32, px }
            }
            _ => return None,
        };
        self.pixels = p.px;
        Some((p.w, p.h))
    }
    /// Les miniatures montrent les textes du projet.
    fn follow_texts(&mut self) {
        let i = &self.document.project.info;
        let texts = [&i.application, &i.caption, &i.url, &i.author, &i.date, &i.release_info, &i.scroll_text].map(String::clone);
        if self.presets.is_empty() || texts != self.preset_texts {
            let made = |k| {
                let [application, caption, url, author, date, release_info, scroll_text] = texts.clone();
                let skin = Skin::preset(k);
                Preview::new(&PatchInfo { application, caption, url, author, date, release_info, scroll_text, skin, ..Default::default() })
            };
            self.presets = (0..PRESET_NAMES.len()).map(made).collect();
            self.preset_texts = texts
        }
    }
}

// ---------------------------------------------------------------- C

/// # Safety
/// `data` désigne `len` octets.
unsafe fn text<'a>(data: *const c_char, len: usize) -> &'a [u8] {
    if data.is_null() || len == 0 { &[] } else { unsafe { std::slice::from_raw_parts(data.cast(), len) } }
}
fn input(json: &[u8]) -> Input {
    Input(serde_json::from_slice(json).unwrap_or(Value::Null))
}

/// Traite la ligne de commande. -1 : ouvrir la fenêtre ; sinon le code de sortie.
#[unsafe(no_mangle)]
pub extern "C" fn rq_start() -> i32 {
    match catch_unwind(cli::start) {
        Ok(cli::Start::Window) => -1,
        Ok(cli::Start::Quit(code)) => code,
        Err(_) => 1,
    }
}
/// Le dossier des réglages et des données ; vide : ceux de l'utilisateur.
///
/// # Safety
/// `dir` désigne `len` octets.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rq_new(dir: *const c_char, len: usize) -> *mut Studio {
    let dir = PathBuf::from(String::from_utf8_lossy(unsafe { text(dir, len) }).into_owned());
    let folders =
        if dir.as_os_str().is_empty() { Folders::of_user() } else { Folders { config: dir.join("config"), data: dir.join("data") } };
    Box::into_raw(Box::new(Studio::new(folders)))
}
/// # Safety
/// `s` vient de `rq_new` et ne sert plus.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rq_free(s: *mut Studio) {
    if !s.is_null() {
        drop(unsafe { Box::from_raw(s) })
    }
}
/// Une réponse, ou `{"error": texte}`. Elle vaut jusqu'à l'appel suivant.
///
/// # Safety
/// `name` et `json` désignent `name_len` et `len` octets.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rq_call(s: &mut Studio, name: *const c_char, name_len: usize, json: *const c_char, len: usize) -> *const c_char {
    let name = String::from_utf8_lossy(unsafe { text(name, name_len) });
    let i = input(unsafe { text(json, len) });
    let reply = catch_unwind(AssertUnwindSafe(|| s.call(&name, &i))).unwrap_or_else(|_| Err(format!("internal error: {name}")));
    let reply = reply.unwrap_or_else(|e| json!({"error": e}));
    // Dans du JSON, un octet nul est toujours écrit \u0000.
    s.reply = CString::new(reply.to_string()).unwrap_or_default();
    s.reply.as_ptr()
}
/// Pixels 0xAARRGGBB, ou nul. Ils valent jusqu'à l'appel suivant.
///
/// # Safety
/// Comme `rq_call`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rq_image(
    s: &mut Studio,
    name: *const c_char,
    name_len: usize,
    json: *const c_char,
    len: usize,
    w: &mut i32,
    h: &mut i32,
) -> *const u32 {
    let name = String::from_utf8_lossy(unsafe { text(name, name_len) });
    let i = input(unsafe { text(json, len) });
    match catch_unwind(AssertUnwindSafe(|| s.image(&name, &i))).ok().flatten() {
        Some(size) if size.0 > 0 && size.1 > 0 => {
            (*w, *h) = size;
            s.pixels.as_ptr()
        }
        _ => std::ptr::null(),
    }
}
/// Nombre de lignes du patch par offset ouvert.
#[unsafe(no_mangle)]
pub extern "C" fn rq_offset_count(s: &mut Studio) -> i32 {
    s.offsets().map_or(0, |m| m.entries.len() as i32)
}
/// Une de ses lignes.
#[unsafe(no_mangle)]
pub extern "C" fn rq_offset(s: &mut Studio, row: i32, offset: &mut u64, old: &mut u8, new: &mut u8) -> bool {
    let Some(e) = s.offsets().ok().and_then(|m| m.entries.get(row as usize)) else { return false };
    (*offset, *old, *new) = (e.offset, e.old_byte, e.new_byte);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn studio(dir: &Path) -> Studio {
        Studio::new(Folders { config: dir.join("c"), data: dir.join("d") })
    }
    fn ask(s: &mut Studio, name: &str, v: Value) -> Value {
        s.call(name, &Input(v)).unwrap_or_else(|e| panic!("{name} : {e}"))
    }

    /// Ouvrir puis enregistrer un formulaire sans y toucher ne change rien.
    #[test]
    fn forms_give_modules_back() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = studio(dir.path());
        ask(&mut s, "open", json!({"path": concat!(env!("CARGO_MANIFEST_DIR"), "/../../studio/tests/modules.rustine")}));
        let before = s.document.project.modules.clone();
        assert_eq!(before.len(), 19);
        for (row, module) in before.iter().enumerate() {
            let open = ask(&mut s, "draft/open", json!({"row": row}));
            let done = ask(&mut s, "draft/check", json!({"module": open["module"], "to": open["to"]}));
            assert_eq!(done, json!({}), "{row}");
            assert_eq!(&s.document.project.modules[row], module)
        }
        assert!(!s.document.dirty())
    }

    #[test]
    fn heavy_data_stays_here() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = studio(dir.path());
        ask(&mut s, "template", json!({"index": 5}));
        let look = ask(&mut s, "look", Value::Null);
        assert!(look.to_string().len() < 8000 && look["background"] == true);
        // un changement venu du panneau garde les images
        ask(&mut s, "look/set", json!({"skin": look["skin"], "key": ""}));
        ask(&mut s, "look/set", json!({"skin": {"accent": 0x123456}, "key": "accent"}));
        assert!(!s.skin().background.is_empty() && s.skin().accent == 0x123456);
        for (name, v) in [
            ("frame", json!({"time": 1})),
            ("sample", json!({"skin": {"angle": 9}, "w": 100, "h": 100})),
            ("card", json!({"key": "preset:12", "w": 90, "h": 90})),
            ("preset", json!({"index": 2, "w": 92, "h": 78})),
        ] {
            let (w, h) = s.image(name, &Input(v)).unwrap();
            assert_eq!(s.pixels.len(), (w * h) as usize, "{name}")
        }
    }
}
