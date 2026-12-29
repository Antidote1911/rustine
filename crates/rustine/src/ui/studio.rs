//! La fenêtre principale : script, sortie, apparence et contrôles.

use super::commands::{Command, ShortcutsForm, item, typed};
use super::kit::*;
use super::look::{Look, Request};
use super::looks::*;
use super::player::Player;
use super::{canvas, forms, style, time};
use crate::build::{Options, Platform, create, stub};
use crate::document::{Document, read_project, versions};
use crate::fonts::Installed;
use crate::i18n::{french, set_french};
use crate::icon;
use crate::review::{Review, description, review};
use crate::settings::Folders;
use eframe::egui::*;
use rustine_core::json::{module_from_json, module_to_json};
use rustine_core::model::{AttachedFile, EventWhen, MODULE_TITLES, Module, Project, jump_targets, keep_jumps};
use rustine_core::skin::{LOGO, PRESET_NAMES, Pixels, Skin, block, pack_image};
use rustine_core::{messages, paths, payload};
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Stdio};
use std::rc::Rc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

const PROJECTS: &str = "Rustine projects (*.rustine *.nopi);;All files (*)";
const TRACKERS: &str = "Tracker modules (*.xm *.mod *.s3m *.XM *.MOD *.S3M);;All files (*)";
const PICTURES: &str = "Images (*.ico *.png *.svg *.bmp *.jpg *.jpeg *.gif *.webp);;All files (*)";

/// Patch fabriqué, listé sous les contrôles.
struct Created {
    label: String,
    path: PathBuf,
    sha256: String,
}
/// Dialogue ouvert ; vrai quand il se ferme.
type Open = Box<dyn FnMut(&mut Studio, &Context) -> bool>;

/// Action d'une ligne, faite une fois la liste dessinée.
type Act = Box<dyn FnOnce(&mut Studio)>;

/// Un saut d'[Event], dessiné dans la marge du script.
struct Jump {
    from: usize,
    /// Le nombre de modules : la fin du patch.
    to: usize,
    /// 0 : contre le texte.
    lane: usize,
    when: EventWhen,
}
const LANE: f32 = 7.0;

/// Un couloir par saut : les plus courts contre le texte, pour croiser le moins possible. Rend aussi le nombre de couloirs.
fn jumps(modules: &[Module]) -> (Vec<Jump>, usize) {
    let targets = jump_targets(modules);
    let mut all: Vec<Jump> = Vec::new();
    for (from, m) in modules.iter().enumerate() {
        if let (Module::Event(e), Some(to)) = (m, targets[from])
            && to != from
        {
            all.push(Jump { from, to, lane: 0, when: e.when })
        }
    }
    let span = |j: &Jump| (j.from.min(j.to), j.from.max(j.to));
    all.sort_by_key(|j| span(j).1 - span(j).0);
    for k in 0..all.len() {
        let (low, high) = span(&all[k]);
        let taken = |lane: usize| all[..k].iter().any(|o| o.lane == lane && span(o).0 <= high && low <= span(o).1);
        all[k].lane = (0..5).find(|&lane| !taken(lane)).unwrap_or(5) // au-delà, ils se partagent le dernier
    }
    let lanes = all.iter().map(|j| j.lane + 1).max().unwrap_or(0);
    (all, lanes)
}

/// Change la liste sans dérouter les sauts : `edit` fait subir le même sort aux modules et à leurs places d'origine.
fn reorder(modules: &mut Vec<Module>, edit: impl FnOnce(&mut Vec<Module>, &mut Vec<Option<usize>>)) {
    let targets = jump_targets(modules);
    let mut origin: Vec<_> = (0..modules.len()).map(Some).collect();
    edit(modules, &mut origin);
    keep_jumps(modules, &targets, &origin)
}

pub struct Studio {
    pub cx: Cx,
    pub document: Document,
    pub look: Look,
    pub player: Player,
    /// Module choisi.
    pub row: Option<usize>,
    review: Review,
    journal: Vec<Created>,
    check: Option<usize>,
    windows: Vec<Open>,
    icon: Picture,
    icons: [Picture; 5],
    logo: Picture,
    fonts: Option<Rc<Installed>>,
    trials: Option<(tempfile::TempDir, usize)>,
    recovery: Option<Instant>,
    title: String,
    dragged: Option<usize>,
    saved_settings: crate::settings::Settings,
    leaving: bool,
    themed: Option<bool>,
    start: Option<f64>,
}

fn blank(cx: &Cx) -> Project {
    let mut p = Project::default();
    (p.info.author, p.info.url, p.info.date) = (cx.settings.author.clone(), cx.settings.url.clone(), canvas::today());
    p
}
/// Lance un programme sans l'attendre.
fn run(program: &Path, arguments: &[&std::ffi::OsStr], dir: &Path) -> bool {
    let mut c = Process::new(program);
    c.args(arguments).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let started = c.spawn();
    started.map(|mut child| std::thread::spawn(move || child.wait())).is_ok()
}
fn open_folder(p: &Path) {
    open_outside(&paths::parent(p))
}
/// Dans le programme habituel du système.
fn open_outside(p: &Path) {
    let program = if cfg!(windows) { "explorer" } else { "xdg-open" };
    run(Path::new(program), &[p.as_os_str()], &paths::parent(p));
}

impl Studio {
    pub fn new(folders: Folders, project: Option<&Path>) -> Self {
        let cx = Cx::new(folders);
        set_french(cx.settings.french);
        messages::set_language(if french() { messages::Language::French } else { messages::Language::English });
        let document = Document::new(blank(&cx), None, false);
        let mut s = Self {
            saved_settings: cx.settings.clone(),
            cx,
            document,
            look: Look::default(),
            player: Player::default(),
            row: None,
            review: Review::default(),
            journal: vec![],
            check: None,
            windows: vec![],
            icon: Picture::default(),
            icons: Default::default(),
            logo: Picture::default(),
            fonts: None,
            trials: None,
            recovery: None,
            title: String::new(),
            dragged: None,
            leaving: false,
            themed: None,
            start: None,
        };
        s.offer_recovery();
        if let Some(p) = project {
            s.open(p)
        } else if s.cx.settings.welcome && s.windows.is_empty() {
            s.welcome()
        }
        s
    }

    // ------------------------------------------------ dialogues

    fn dialog<T: 'static>(&mut self, form: impl Form<T> + 'static, then: impl FnOnce(&mut Self, T) + 'static) {
        self.show(Dialog::new(form), then)
    }
    fn show<T: 'static>(&mut self, mut dialog: Dialog<T>, then: impl FnOnce(&mut Self, T) + 'static) {
        let mut then = Some(then);
        self.windows.push(Box::new(move |s, ctx| match dialog.show(ctx, &mut s.cx) {
            None => false,
            Some(result) => {
                if let (Some(t), Some(then)) = (result, then.take()) {
                    then(s, t)
                }
                true
            }
        }))
    }
    /// Le numéro du bouton choisi.
    fn ask(&mut self, text: String, buttons: &'static [&'static str], then: impl FnOnce(&mut Self, usize) + 'static) {
        let mut then = Some(then);
        self.windows.push(Box::new(move |s, ctx| {
            let Some(i) = message(ctx, "ask", &text, buttons) else { return false };
            if let Some(then) = then.take() {
                then(s, i)
            }
            true
        }))
    }
    fn pick(
        &mut self,
        want: Want,
        title: &'static str,
        key: &'static str,
        kinds: String,
        then: impl FnOnce(&mut Self, Vec<PathBuf>) + 'static,
    ) {
        let (mut picker, mut want, mut then) = (Picker::default(), Some(want), Some(then));
        self.windows.push(Box::new(move |s, ctx| {
            if let Some(want) = want.take() {
                picker.open(ctx, &mut s.cx, want, title, key, &kinds)
            }
            if let Some(found) = picker.poll(&mut s.cx) {
                if let Some(then) = then.take() {
                    then(s, found)
                }
                return true;
            }
            !picker.waiting()
        }))
    }
    /// Travail long, hors du fil de la fenêtre.
    fn work<T: Send + 'static>(&mut self, job: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut Self, T) + 'static) {
        let (send, receive) = channel();
        std::thread::spawn(move || send.send(job()));
        let mut then = Some(then);
        self.windows.push(Box::new(move |s, ctx| {
            if let Ok(t) = receive.try_recv() {
                if let Some(then) = then.take() {
                    then(s, t)
                }
                return true;
            }
            modal(ctx, Id::unique("work"), "Rustine", 220.0, |ui| ui.vertical_centered(|ui| ui.spinner()));
            ctx.request_repaint_after(Duration::from_millis(30));
            false
        }))
    }
    pub fn busy(&self) -> bool {
        !self.windows.is_empty() || self.cx.alerting()
    }

    // ------------------------------------------------ projet

    /// Le projet a changé : tout ce qui l'affiche suit.
    fn refresh(&mut self) {
        let p = &self.document.project;
        self.row = (!p.modules.is_empty()).then(|| self.row.unwrap_or(0).min(p.modules.len() - 1));
        self.look.set_info(&p.info);
        self.check = None;
        self.themed = None; // les textures dépendent aussi du projet
        self.recovery = Some(Instant::now() + Duration::from_millis(700));
        self.inspect()
    }
    fn inspect(&mut self) {
        let s = &self.cx.settings;
        self.review = review(&self.document.project, s.linux, s.windows)
    }
    fn changed(&mut self) {
        if self.document.changed("") {
            self.refresh()
        }
    }
    /// Reprend les changements de l'éditeur d'apparence.
    fn absorb(&mut self) {
        let Some(key) = self.look.edited.take() else { return };
        let info = &mut self.document.project.info;
        let music = std::mem::take(&mut info.music);
        *info = self.look.info.clone();
        info.music = music;
        if self.document.changed(&key) {
            self.recovery = Some(Instant::now() + Duration::from_millis(700));
            self.look.set_info(&self.document.project.info);
            self.inspect()
        }
    }
    pub fn commit(&mut self) {
        self.look.commit();
        self.absorb()
    }
    pub fn set_project(&mut self, p: Project, path: Option<PathBuf>, dirty: bool) {
        self.document = Document::new(p, path, dirty);
        self.look.forget();
        self.row = Some(0);
        self.refresh()
    }
    fn undo(&mut self, back: bool) {
        self.commit();
        if if back { self.document.undo() } else { self.document.redo() } {
            self.refresh()
        }
    }
    fn offer_recovery(&mut self) {
        let file = self.cx.folders.recovery();
        let Ok(p) = read_project(&file) else { return };
        self.ask(tr!("An unsaved project was found. Restore it?").into(), &["Yes", "No"], move |s, answer| {
            if answer == 0 {
                s.set_project(p, None, true)
            } else {
                let _ = std::fs::remove_file(file);
            }
        })
    }
    /// Continue une fois le travail enregistré ou abandonné.
    fn save_if_needed(&mut self, then: impl FnOnce(&mut Self) + 'static) {
        self.commit();
        if !self.document.dirty() {
            return then(self);
        }
        self.ask(tr!("Save changes on current project before close?").into(), &["Yes", "No", "Cancel"], |s, answer| match answer {
            0 => s.save(false, then),
            1 => {
                let _ = std::fs::remove_file(s.cx.folders.recovery());
                s.recovery = None;
                then(s)
            }
            _ => {}
        })
    }
    pub fn save(&mut self, as_new: bool, then: impl FnOnce(&mut Self) + 'static) {
        self.commit();
        let write = |s: &mut Self, p: &Path| match s.document.save(p, &s.cx.folders) {
            Ok(()) => {
                s.cx.settings.add_recent(s.document.path.as_ref().unwrap());
                s.document.update_recovery(&s.cx.folders);
                true
            }
            Err(e) => {
                s.cx.alert(e);
                false
            }
        };
        if let Some(p) = self.document.path.clone().filter(|_| !as_new) {
            if write(self, &p) {
                then(self)
            }
            return;
        }
        let name = match &self.document.path {
            Some(p) => paths::file_name(p),
            None => {
                let clean = |c: char| if c.is_alphanumeric() || " _.-".contains(c) { c } else { '_' };
                let name: String = one_line(&self.document.project.info.application).chars().map(clean).collect();
                format!("{}.rustine", if name.is_empty() { "project" } else { &name })
            }
        };
        self.pick(Want::Save(name), "Save", "projects", tr!(PROJECTS).into(), move |s, found| {
            let mut p = found[0].clone();
            let added = p.extension().is_none();
            if added {
                p.set_extension("rustine");
            }
            let go = move |s: &mut Self| write(s, &p);
            // le sélecteur n'a demandé que pour le nom sans extension
            if added && found[0].with_extension("rustine").exists() {
                let text = tr!("Replace %1?", paths::file_name(&found[0].with_extension("rustine")));
                s.ask(text, &["Yes", "No"], move |s, answer| {
                    if answer == 0 && go(s) {
                        then(s)
                    }
                })
            } else if go(s) {
                then(s)
            }
        })
    }
    fn open(&mut self, p: &Path) {
        let p = p.to_path_buf();
        self.save_if_needed(move |s| match read_project(&p) {
            Ok(project) => {
                let whole = std::path::absolute(&p).unwrap_or(p);
                s.cx.settings.remember_dir("projects", &whole);
                s.cx.settings.add_recent(&whole);
                s.set_project(project, Some(whole), false)
            }
            Err(e) => s.cx.alert(e),
        })
    }
    fn choose_project(&mut self) {
        self.pick(Want::File, "Open", "projects", tr!(PROJECTS).into(), |s, found| s.open(&found[0]))
    }
    fn template(&mut self, i: usize) {
        self.save_if_needed(move |s| {
            let mut p = blank(&s.cx);
            p.info.skin = Skin::preset(i);
            p.info.application = tr!("My application").into();
            p.info.caption = tr!("Update 1.0").into();
            p.info.release_info = format!("{}\n\n• ", tr!("What's new"));
            s.set_project(p, None, true)
        })
    }
    fn versions(&mut self) {
        let Some(p) = &self.document.path else { return self.cx.alert(tr!("No previous version for this project.")) };
        let all = versions(&self.cx.folders.versions(p));
        if all.is_empty() {
            return self.cx.alert(tr!("No previous version for this project."));
        }
        self.dialog(VersionsForm::new(all), |s, p: PathBuf| match read_project(&p) {
            Ok(project) => {
                s.commit();
                s.document.project = project;
                s.changed()
            }
            Err(e) => s.cx.alert(e),
        })
    }

    // ------------------------------------------------ fabrication

    fn create(&mut self) {
        self.commit();
        let (linux, windows) = (self.cx.settings.linux, self.cx.settings.windows);
        let r = review(&self.document.project, linux, windows);
        if !r.errors.is_empty() {
            return self.cx.alert(r.errors.join("\n"));
        }
        if r.warnings.is_empty() {
            return self.choose_output(linux, windows);
        }
        let text = r.warnings.join("\n") + tr!("\n\nCreate the patch anyway?");
        self.ask(text, &["Yes", "No"], move |s, answer| {
            if answer == 0 {
                s.choose_output(linux, windows)
            }
        })
    }
    fn choose_output(&mut self, linux: bool, windows: bool) {
        let last = self.cx.settings.last_patch.clone();
        if let Some(d) = last.as_ref().or(self.document.path.as_ref())
            && self.cx.settings.dir("patches").is_none()
        {
            self.cx.settings.remember_dir("patches", d)
        }
        let name = last.map_or("patch".into(), |p| paths::file_name(&p));
        self.pick(Want::Save(name), "Create Patch", "patches", String::new(), move |s, found| {
            let text = paths::text(&found[0]);
            let cut = text.len().saturating_sub(4);
            let base = if text.get(cut..).is_some_and(|e| e.eq_ignore_ascii_case(".exe")) {
                PathBuf::from(&text[..cut])
            } else {
                found[0].clone()
            };
            let mut outputs = vec![];
            if linux {
                outputs.push((Platform::Linux, base.clone()))
            }
            if windows {
                outputs.push((Platform::Windows, paths::appended(&base, ".exe")))
            }
            if let Some((_, p)) = outputs.iter().find(|o| o.1.is_dir()) {
                let text = format!("{}{}", p.display(), tr!(" is a folder."));
                return s.cx.alert(text);
            }
            let old: Vec<String> = outputs.iter().filter(|o| o.1.exists()).map(|o| paths::text(&o.1)).collect();
            if old.is_empty() {
                return s.build(outputs, base);
            }
            s.ask(tr!("Overwrite?\n").to_string() + &old.join("\n"), &["Yes", "No"], move |s, answer| {
                if answer == 0 {
                    s.build(outputs, base)
                }
            })
        })
    }
    fn build(&mut self, outputs: Vec<(Platform, PathBuf)>, base: PathBuf) {
        let s = &mut self.cx.settings;
        s.last_patch = Some(base.clone());
        let options = Options { packer: if s.pack { s.packer.clone() } else { String::new() }, protect: s.protect };
        let run_after = s.run_after;
        let project = self.document.project.clone();
        let linux = outputs.iter().any(|o| o.0 == Platform::Linux);
        let job = move || {
            let mut done = vec![];
            for (platform, p) in outputs {
                match create(&project, platform, &p, &options) {
                    Ok(sha256) => {
                        let kb = p.metadata().map_or(0, |m| m.len()) / 1024;
                        let label = format!("{}  {}{}  ({kb} KB)", time::now().3, tr!("Patcher created: "), p.display());
                        done.push(Created { label, path: p, sha256 })
                    }
                    Err(e) => return (done, Some(e)),
                }
            }
            (done, None)
        };
        self.work(job, move |s, (done, error)| {
            s.journal.splice(0..0, done);
            s.check = Some(s.problems());
            if let Some(e) = error {
                return s.cx.alert(e);
            }
            let dir = paths::parent(&base);
            if run_after {
                let ok =
                    if linux { run(&base, &[], &dir) } else { run(Path::new("wine"), &[paths::appended(&base, ".exe").as_os_str()], &dir) };
                if !ok {
                    s.cx.alert(tr!("Can't run the patcher."))
                }
            }
        })
    }
    fn simulate(&mut self) {
        self.commit();
        let platform = if cfg!(windows) { Platform::Windows } else { Platform::Linux };
        let r = review(&self.document.project, !cfg!(windows), cfg!(windows));
        if !r.errors.is_empty() {
            return self.cx.alert(r.errors.join("\n"));
        }
        self.pick(Want::Folder, "Folder where the patch would be", "simulate", String::new(), move |s, found| {
            let dir = found[0].clone();
            s.cx.settings.dirs.insert("simulate".into(), dir.clone());
            if s.trials.is_none() {
                s.trials = tempfile::tempdir().ok().map(|d| (d, 0))
            }
            let Some((folder, n)) = &mut s.trials else { return s.cx.alert(tr!("Can't write file to disk!")) };
            *n += 1; // le précédent est peut-être encore ouvert
            let file = folder.path().join(format!("patch{n}{}", std::env::consts::EXE_SUFFIX));
            let (project, output) = (s.document.project.clone(), file.clone());
            s.work(
                move || create(&project, platform, &output, &Options::default()),
                move |s, result| {
                    let arguments = ["/simulate".as_ref(), "/mute".as_ref(), "/startupworkdir".as_ref(), dir.as_os_str()];
                    match result {
                        Err(e) => s.cx.alert(e),
                        Ok(_) if !run(&file, &arguments, &dir) => s.cx.alert(tr!("Can't run the patcher.")),
                        Ok(_) => {}
                    }
                },
            )
        })
    }

    // ------------------------------------------------ modules

    fn insert(&mut self, m: Module) {
        let at = self.row.map_or(0, |r| r + 1);
        reorder(&mut self.document.project.modules, |all, origin| {
            all.insert(at, m);
            origin.insert(at, None)
        });
        self.row = Some(at);
        self.changed()
    }
    fn edit(&mut self, i: usize) {
        let p = &self.document.project;
        let Some(m) = p.modules.get(i) else { return };
        let dialog = forms::module_dialog(m, p, i);
        self.row = Some(i);
        self.show(dialog, move |s, m| {
            s.document.project.modules[i] = m;
            s.changed()
        })
    }
    fn remove(&mut self, i: usize) {
        if i < self.document.project.modules.len() {
            reorder(&mut self.document.project.modules, |all, origin| {
                all.remove(i);
                origin.remove(i);
            });
            self.row = self.row.map(|r| if i < r { r - 1 } else { r }); // la ligne choisie le reste
            self.changed()
        }
    }
    fn move_module(&mut self, from: usize, to: usize) {
        let all = &mut self.document.project.modules;
        if from < all.len() && to < all.len() && from != to {
            reorder(all, |all, origin| {
                let m = all.remove(from);
                all.insert(to, m);
                let o = origin.remove(from);
                origin.insert(to, o)
            });
            self.row = Some(to);
            self.changed()
        }
    }
    fn paste(&mut self, text: &str) {
        if let Some(m) = module_from_json(text.as_bytes()) {
            self.insert(m)
        }
    }
    fn import_attachments(&mut self) {
        self.pick(Want::Files, "Import", "files", String::new(), |s, found| {
            for p in found {
                let Some(data) = s.cx.load(&p) else { continue };
                let mut a = AttachedFile { path: paths::file_name(&p), data, ..Default::default() };
                a.attributes.executable = forms::is_executable(&p);
                s.document.project.modules.push(a.into())
            }
            s.row = s.document.project.modules.len().checked_sub(1);
            s.changed()
        })
    }

    // ------------------------------------------------ icône, musique, images

    fn set_icon(&mut self, p: &Path) {
        match icon::from_file(p) {
            Some(ico) => {
                self.document.project.info.icon = ico;
                self.document.project.info.icon_path = paths::text(p);
                self.changed()
            }
            None => self.cx.alert(format!("{}{}", tr!("This file is not a supported image.\n"), p.display())),
        }
    }
    fn choose_music(&mut self) {
        self.pick(Want::File, "Open", "music", tr!(TRACKERS).into(), |s, found| s.set_music(&found[0]))
    }
    fn set_music(&mut self, p: &Path) {
        let Some(data) = payload::read_file(p) else {
            return self.cx.alert(format!("{}{}", tr!("Can not find music file!\n"), p.display()));
        };
        if rustine_music::Music::new(&data).is_none() {
            return self.cx.alert(tr!("This file is not a supported module (*.xm, *.mod, *.s3m)."));
        }
        self.cx.settings.remember_dir("music", p);
        self.document.project.info.music = data;
        self.document.project.info.music_path = paths::text(p);
        self.changed()
    }
    fn step_music(&mut self, ctx: &Context, by: i32) {
        let current = PathBuf::from(&self.document.project.info.music_path);
        let known = (!self.document.project.info.music_path.is_empty()).then(|| paths::parent(&current));
        let Some(dir) = known.or(self.cx.settings.dir("music").cloned()) else { return };
        let tracker = |p: &PathBuf| p.extension().is_some_and(|x| ["xm", "mod", "s3m"].iter().any(|t| x.eq_ignore_ascii_case(t)));
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(tracker).collect();
        files.sort_by_key(|p| paths::file_name(p).to_lowercase());
        if files.is_empty() {
            return;
        }
        let at = files.iter().position(|p| p.file_name() == current.file_name());
        let to = at.map_or(0, |i| (i as i32 + by).rem_euclid(files.len() as i32) as usize);
        let playing = self.player.playing();
        self.set_music(&files[to]);
        self.player.set_music(ctx, &self.document.project.info.music);
        if playing {
            self.player.play()
        }
    }
    fn choose_image(&mut self, logo: bool) {
        self.pick(Want::File, "Open", "images", tr!(PICTURES).into(), move |s, found| {
            let Some(image) = payload::read_file(&found[0]).and_then(|d| icon::load_image(&d)) else {
                return s.cx.alert(tr!("This picture can't be read."));
            };
            let most = if logo { (512, 512) } else { (1000, 750) }; // au-delà, du poids pour rien
            let image = if image.width() > most.0 || image.height() > most.1 {
                image::DynamicImage::from(image).resize(most.0, most.1, image::imageops::FilterType::Triangle).into_rgba8()
            } else {
                image
            };
            let (w, h) = (image.width() as i32, image.height() as i32);
            let px = image.pixels().map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]])).collect();
            let mut skin = s.look.info.skin.clone();
            let packed = pack_image(&Pixels { w, h, px });
            if logo {
                let b = &skin.logo; // le bloc prend la forme de l'image
                let k = (f64::from(b.w) / f64::from(w)).min(f64::from(b.h) / f64::from(h));
                let (fw, fh) = ((f64::from(w) * k).round() as i32, (f64::from(h) * k).round() as i32);
                skin.logo = block(b.x + (b.w - fw) / 2, b.y + (b.h - fh) / 2, fw, fh);
                skin.logo_image = packed
            } else {
                skin.background = packed
            }
            s.look.apply(skin, "");
            if logo {
                s.look.canvas.select(Some(LOGO))
            }
        })
    }
    fn export_png(&mut self) {
        self.commit();
        let shot = self.look.canvas.snapshot(&self.look.info.skin);
        self.pick(Want::Save("preview.png".into()), "Export PNG...", "images", "PNG (*.png)".into(), move |s, found| {
            let mut p = found[0].clone();
            if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")) {
                p = paths::appended(&p, ".png")
            }
            let rgb = shot.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]).collect();
            let image = image::RgbImage::from_raw(shot.w as u32, shot.h as u32, rgb).expect("taille de la fenêtre");
            s.write_new(&found[0], p, move |p| image.save_with_format(p, image::ImageFormat::Png).map_err(|e| e.to_string()))
        })
    }
    fn save_skin(&mut self) {
        self.commit();
        let folder = self.cx.folders.skins();
        let _ = std::fs::create_dir_all(&folder);
        self.cx.settings.dirs.insert("skins-saved".into(), folder);
        let skin = self.look.info.skin.clone();
        let kinds = format!("{} (*.rustineskin)", tr!("Skin"));
        self.pick(Want::Save("skin.rustineskin".into()), "Save this look...", "skins-saved", kinds, move |s, found| {
            let mut p = found[0].clone();
            if p.extension().is_none_or(|x| x != "rustineskin") {
                p = paths::appended(&p, ".rustineskin")
            }
            s.write_new(&found[0], p, move |p| write_skin(p, &skin).map_err(|e| e.to_string()))
        })
    }
    /// Écrit un fichier ; si son extension vient d'être ajoutée, le sélecteur n'a pas demandé de le remplacer.
    fn write_new(&mut self, asked: &Path, p: PathBuf, write: impl FnOnce(&Path) -> Result<(), String> + 'static) {
        let go = move |s: &mut Self, p: &Path| {
            if let Err(e) = write(p) {
                s.cx.alert(e)
            }
        };
        if p == asked || !p.exists() {
            return go(self, &p);
        }
        self.ask(tr!("Replace %1?", paths::file_name(&p)), &["Yes", "No"], move |s, answer| {
            if answer == 0 {
                go(s, &p)
            }
        })
    }
    fn open_skin(&mut self, p: &Path) {
        match read_skin(p) {
            Ok(skin) => self.look.apply(skin, ""),
            Err(e) => self.cx.alert(e),
        }
    }

    fn request(&mut self, r: Request) {
        self.commit();
        let info = self.look.info.clone();
        let apply = |s: &mut Self, skin: Skin| s.look.apply(skin, "");
        match r {
            Request::Undo => self.undo(true),
            Request::Redo => self.undo(false),
            Request::Layers => self.dialog(LayersForm::new(&info, self.look.canvas.selected), |s, (skin, l)| {
                s.look.apply(skin, "");
                s.look.canvas.select(l)
            }),
            Request::Fonts => {
                let fonts = self.fonts.get_or_insert_with(|| Rc::new(Installed::load())).clone();
                self.dialog(FontForm::new(&info, fonts, &self.cx), apply)
            }
            Request::Buttons => self.dialog(ButtonsForm(info.skin), apply),
            Request::Progress => self.dialog(ProgressForm::new(&info), apply),
            Request::Gradient => self.dialog(GradientForm::new(&info), apply),
            Request::Gallery => self.dialog(Gallery::new(&info, self.cx.folders.skins()), apply),
            Request::SaveSkin => self.save_skin(),
            Request::OpenSkin(Some(p)) => self.open_skin(&p),
            Request::OpenSkin(None) => {
                let kinds = format!("{} (*.rustineskin *.nopiskin)", tr!("Skin"));
                self.pick(Want::File, "Open a skin...", "skins", kinds, |s, found| s.open_skin(&found[0]))
            }
            Request::Image { logo } => self.choose_image(logo),
            Request::ExportPresetImages => self.pick(Want::Folder, "Export preset images...", "images", String::new(), |s, found| {
                s.work(
                    move || export_preset_images(&found[0]),
                    |s, result| match result {
                        Ok(folder) => {
                            s.cx.settings.dirs.insert("images".into(), folder.clone());
                            s.ask(tr!("PNG files saved in\n%1", folder.display()), &["Open folder", "Close"], move |_, answer| {
                                if answer == 0 {
                                    open_outside(&folder)
                                }
                            })
                        }
                        Err(e) => s.cx.alert(e),
                    },
                )
            }),
            Request::Alert(text) => self.cx.alert(text),
        }
    }

    pub fn command(&mut self, ctx: &Context, c: Command, text: &str) {
        let row = self.row;
        match c {
            Command::New => self.save_if_needed(|s| s.set_project(blank(&s.cx), None, false)),
            Command::Open => self.choose_project(),
            Command::Save => self.save(false, |_| {}),
            Command::SaveAs => self.save(true, |_| {}),
            Command::Create => self.create(),
            Command::Simulate => self.simulate(),
            Command::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
            Command::Preferences => self.dialog(PreferencesForm::new(&self.cx), |_, ()| {}),
            Command::Undo => self.undo(true),
            Command::Redo => self.undo(false),
            Command::Paste => self.paste(text),
            _ => {
                let Some(i) = row else { return };
                match c {
                    Command::Edit => self.edit(i),
                    Command::Remove => self.remove(i),
                    Command::Copy => ctx.copy_text(module_to_json(&self.document.project.modules[i])),
                    Command::Up if i > 0 => self.move_module(i, i - 1),
                    Command::Down => self.move_module(i, i + 1),
                    _ => {}
                }
            }
        }
    }

    // ------------------------------------------------ accueil, à propos

    fn welcome(&mut self) {
        let recent: Vec<PathBuf> = self.cx.settings.recent.iter().filter(|p| p.exists()).cloned().collect();
        // Ne pas recopier les images des modèles à chaque rafraîchissement.
        let palettes: Vec<_> = (0..PRESET_NAMES.len())
            .map(|i| {
                let s = Skin::preset(i);
                [s.top, s.panel, s.accent].map(color32)
            })
            .collect();
        enum Go {
            Recent(PathBuf),
            Template(usize),
            Open,
            Close,
        }
        self.windows.push(Box::new(move |s, ctx| {
            let shown = modal(ctx, Id::unique("welcome"), tr!("Welcome"), 680.0, |ui| {
                let mut go = None;
                ui.heading(RichText::new("Rustine").size(28.0).strong());
                ui.columns(2, |ui| {
                    let left = &mut ui[0];
                    left.label(tr!("Recent projects"));
                    ScrollArea::vertical().max_height(260.0).min_scrolled_height(260.0).auto_shrink(false).show(left, |ui| {
                        for p in &recent {
                            let b = Button::new(paths::file_name(p)).truncate().min_size(vec2(ui.available_width(), 26.0));
                            if ui.add(b).on_hover_text(paths::text(p)).clicked() {
                                go = Some(Go::Recent(p.clone()))
                            }
                        }
                        if recent.is_empty() {
                            ui.weak(tr!("(empty)"));
                        }
                    });
                    let right = &mut ui[1];
                    right.label(tr!("New from template"));
                    right.columns(2, |ui| {
                        for (i, name) in PRESET_NAMES.iter().enumerate() {
                            let ui = &mut ui[i % 2];
                            let r = ui.add(Button::new(indented(name, 56.0)).min_size(vec2(ui.available_width(), 40.0)));
                            r.widget_info(|| WidgetInfo::labeled(Role::Button, true, *name));
                            let [top, panel, accent] = palettes[i];
                            let at = Rect::from_min_size(r.rect.left_center() + vec2(8.0, -11.0), vec2(48.0, 22.0));
                            let p = ui.painter();
                            p.rect_filled(at, 0.0, top);
                            p.rect_filled(at.shrink(4.0), 0.0, panel);
                            p.rect_filled(Rect::from_min_size(at.min + vec2(8.0, 8.0), vec2(15.0, 6.0)), 0.0, accent);
                            if r.clicked() {
                                go = Some(Go::Template(i))
                            }
                        }
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    check(ui, &mut s.cx.settings.welcome, "Show at startup");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(tr!("Close")).clicked() {
                            go = Some(Go::Close)
                        }
                        if ui.button(tr!("Open Project")).clicked() {
                            go = Some(Go::Open)
                        }
                    })
                });
                go
            });
            match shown.inner.or((shown.escape || shown.enter).then_some(Go::Close)) {
                None => return false,
                Some(Go::Recent(p)) => s.open(&p),
                Some(Go::Template(i)) => s.template(i),
                Some(Go::Open) => s.choose_project(),
                Some(Go::Close) => {}
            }
            true
        }))
    }
    /// La notice est dans le programme : elle est copiée, puis ouverte dans le navigateur.
    fn manual(&mut self) {
        let page =
            include_str!("../../../../docs/manual.html").replacen("lang=\"en\"", if french() { "lang=\"fr\"" } else { "lang=\"en\"" }, 1);
        let to = self.cx.folders.data.join("manual.html");
        let written = std::fs::create_dir_all(&self.cx.folders.data).and_then(|()| std::fs::write(&to, page));
        match written {
            Ok(()) => open_outside(&to),
            Err(e) => self.cx.alert(e.to_string()),
        }
    }
    fn about(&mut self) {
        self.windows.push(Box::new(|s, ctx| {
            let shown = modal(ctx, Id::unique("about"), tr!("About"), 440.0, |ui| {
                ui.vertical_centered(|ui| {
                    s.logo.show(ui, vec2(420.0, 150.0));
                    ui.heading(format!("Rustine {}", env!("CARGO_PKG_VERSION")));
                    ui.label(tr!("An old-school patcher for Linux and Windows."));
                    ui.label(tr!("Based on the ideas of diablo2oo2's Universal Patcher 2."));
                    ui.add_space(6.0);
                    ui.label(format!("{} egui, fancy-regex, iced-x86, tiny-skia", tr!("Libraries:")));
                    ui.weak(tr!("Free software, GNU GPL version 3"));
                    ui.add_space(6.0);
                    ui.button(tr!("Close")).clicked()
                })
                .inner
            });
            shown.inner || shown.escape || shown.enter
        }))
    }

    // ------------------------------------------------ affichage

    fn menus(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let mut run = None;
        let has = self.row.is_some();
        MenuBar::new().ui(ui, |ui| {
            ui.menu_button(label("&Project"), |ui| {
                let entry = |ui: &mut Ui, c, on, run: &mut Option<Command>, s: &Self| {
                    if item(ui, c, &s.cx.settings, on) {
                        *run = Some(c)
                    }
                };
                entry(ui, Command::New, true, &mut run, self);
                ui.menu_button(tr!("New from template"), |ui| {
                    for (i, name) in PRESET_NAMES.iter().enumerate() {
                        if ui.button(*name).clicked() {
                            self.template(i)
                        }
                    }
                });
                entry(ui, Command::Open, true, &mut run, self);
                ui.menu_button(label("&Recent"), |ui| {
                    let recent: Vec<PathBuf> = self.cx.settings.recent.iter().filter(|p| p.exists()).cloned().collect();
                    for p in &recent {
                        if ui.button(paths::text(p)).clicked() {
                            self.open(p)
                        }
                    }
                    if recent.is_empty() {
                        ui.add_enabled(false, Button::new(tr!("(empty)")));
                    }
                });
                entry(ui, Command::Save, true, &mut run, self);
                entry(ui, Command::SaveAs, true, &mut run, self);
                if ui.button(tr!("Project versions...")).clicked() {
                    self.versions()
                }
                ui.separator();
                entry(ui, Command::Create, true, &mut run, self);
                ui.scope(|ui| entry(ui, Command::Simulate, true, &mut run, self))
                    .response
                    .on_hover_text(tr!("shows what the Linux patch would do, without writing anything"));
                ui.separator();
                entry(ui, Command::Undo, self.document.can_undo(), &mut run, self);
                entry(ui, Command::Redo, self.document.can_redo(), &mut run, self);
                ui.separator();
                entry(ui, Command::Quit, true, &mut run, self)
            });
            ui.menu_button(label("&Module"), |ui| self.module_menu(ui, has));
            ui.menu_button(label("&View"), |ui| {
                if ui.button(tr!("Welcome")).clicked() {
                    self.welcome()
                }
                if check(ui, &mut self.cx.settings.light, "Light studio theme").changed() {
                    self.themed = None
                }
                if ui.button(tr!("Keyboard shortcuts...")).clicked() {
                    self.dialog(ShortcutsForm::new(&self.cx.settings), |_, ()| {})
                }
                if ui.button(tr!("Default layout")).clicked() {
                    ui.memory_mut(|m| m.reset_areas());
                    ui.data_mut(|d| d.clear());
                    self.look.canvas.zoom = 1.0
                }
            });
            ui.menu_button(label("&Info"), |ui| {
                if item(ui, Command::Preferences, &self.cx.settings, true) {
                    run = Some(Command::Preferences)
                }
                if ui.button(tr!("Manual")).clicked() {
                    self.manual()
                }
                if ui.button(label("&About")).clicked() {
                    self.about()
                }
            })
        });
        if let Some(c) = run {
            self.command(&ctx, c, "")
        }
    }
    fn add_menu(&mut self, ui: &mut Ui) {
        for (i, name) in MODULE_TITLES.iter().enumerate() {
            if ui.button(tr!(name)).clicked()
                && let Some(m) = Module::new(i)
            {
                self.insert(m) // se règle ensuite, par un double-clic
            }
        }
    }
    fn module_menu(&mut self, ui: &mut Ui, has: bool) {
        let ctx = ui.ctx().clone();
        let run = |s: &mut Self, ui: &mut Ui, c, on| {
            if item(ui, c, &s.cx.settings, on) {
                s.command(&ctx, c, "")
            }
        };
        run(self, ui, Command::Edit, has);
        ui.menu_button(tr!("Add"), |ui| self.add_menu(ui));
        run(self, ui, Command::Remove, has);
        run(self, ui, Command::Copy, has);
        if item(ui, Command::Paste, &self.cx.settings, true) {
            ctx.send_viewport_cmd(ViewportCommand::RequestPaste)
        }
        run(self, ui, Command::Up, has);
        run(self, ui, Command::Down, has);
        ui.separator();
        if ui.add_enabled(has, Button::new(tr!("Clear List"))).clicked() {
            self.ask(tr!("Remove all modules?").into(), &["Yes", "No"], |s, answer| {
                if answer == 0 {
                    s.document.project.modules.clear();
                    s.changed()
                }
            })
        }
        if ui.button(tr!("Import multiple file attachments")).clicked() {
            self.import_attachments()
        }
    }
    fn toolbar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            let buttons = [
                ("Welcome", None),
                ("New Project", Some(Command::New)),
                ("Open Project", Some(Command::Open)),
                ("Save Project", Some(Command::Save)),
            ];
            for (i, (name, c)) in buttons.into_iter().enumerate() {
                let r = ui.add(Button::new(indented(tr!(name), 24.0)).min_size(vec2(0.0, 28.0)));
                let at = Rect::from_center_size(r.rect.left_center() + vec2(17.0, 0.0), Vec2::splat(18.0));
                self.icons[i].paint(ui.painter(), at, Color32::WHITE);
                if r.clicked() {
                    match c {
                        Some(c) => self.command(&ctx, c, ""),
                        None => self.welcome(),
                    }
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (fill, ink) = style::accent(self.cx.settings.light);
                let b = Button::new(RichText::new(tr!("Create Patch")).color(ink).strong()).fill(fill).min_size(vec2(130.0, 28.0));
                if ui.add(b).clicked() {
                    self.create()
                }
            })
        });
    }

    fn problem_of(&self, i: usize) -> Option<&'static str> {
        let start = format!("#{} ", i + 1);
        let has = |all: &[String]| all.iter().any(|t| t.starts_with(&start));
        if has(&self.review.errors) { Some("✖") } else { has(&self.review.warnings).then_some("⚠") }
    }
    fn script(&mut self, ui: &mut Ui) {
        ui.strong(tr!("Patch Script"));
        ui.horizontal(|ui| {
            let most = ui.ctx().content_rect().bottom() - ui.next_widget_position().y - 60.0;
            ui.menu_button(tr!("Add"), |ui| {
                ui.set_max_height(most); // 400 sinon
                ScrollArea::vertical().show(ui, |ui| self.add_menu(ui))
            });
            for (icon, tip, by) in [("⏶", "Move item UP", -1), ("⏷", "Move item DOWN", 1)] {
                if ui.button(icon).on_hover_text(tr!(tip)).clicked()
                    && let Some(i) = self.row
                    && let Some(to) = i.checked_add_signed(by)
                {
                    self.move_module(i, to)
                }
            }
        });
        const ROW: f32 = 42.0;
        let count = self.document.project.modules.len();
        let height = ui.available_height();
        let mut act: Option<Act> = None;
        let mut menu = false;
        let (jumps, lanes) = jumps(&self.document.project.modules);
        let margin = if lanes == 0 { 0.0 } else { 10.0 + lanes as f32 * LANE };
        Frame::new().fill(ui.visuals().extreme_bg_color).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().id_salt("script").auto_shrink(false).max_height(height).show_rows(ui, ROW, count, |ui, rows| {
                let top = ui.cursor().top() - rows.start as f32 * ROW;
                for i in rows {
                    let (r, row) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click_and_drag());
                    let name = tr!(self.document.project.modules[i].title());
                    let about = description(&self.document.project, i);
                    let on = self.row == Some(i);
                    row.widget_info(|| WidgetInfo::selected(Role::ListItem, true, on, format!("{} {name}", i + 1)));
                    let v = ui.visuals();
                    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                    if on {
                        p.rect_filled(r, 0.0, v.selection.bg_fill);
                    } else if row.hovered() {
                        p.rect_filled(r, 0.0, v.faint_bg_color);
                    }
                    p.hline(r.x_range(), r.bottom(), v.widgets.noninteractive.bg_stroke);
                    let mut x = r.left() + margin + 6.0;
                    if let Some(mark) = self.problem_of(i) {
                        let color = if mark == "✖" { v.error_fg_color } else { v.warn_fg_color };
                        p.text(pos2(x, r.top() + 12.0), Align2::LEFT_CENTER, mark, FontId::proportional(13.0), color);
                        x += 18.0
                    }
                    let line = |text: String, y: f32, font: FontId, color: Color32, x: f32| {
                        let mut job = text::LayoutJob::simple_singleline(text, font, color);
                        job.wrap = text::TextWrapping::truncate_at_width(r.right() - 34.0 - x);
                        p.galley(pos2(x, y), p.layout_job(job), color);
                    };
                    line(format!("{}  {name}", i + 1), r.top() + 4.0, FontId::proportional(13.5), v.strong_text_color(), x);
                    line(about.clone(), r.top() + 22.0, FontId::proportional(12.0), v.weak_text_color(), r.left() + margin + 22.0);
                    // Les sauts : un trait par couloir, du départ (sous le milieu de la ligne) à la flèche (au-dessus).
                    let edge = r.left() + margin;
                    for j in jumps.iter().filter(|j| (j.from.min(j.to)..=j.from.max(j.to)).contains(&i)) {
                        let color = match j.when {
                            EventWhen::Fails => Color32::from_rgb(0xD8, 0x57, 0x4F),
                            EventWhen::Succeeds => Color32::from_rgb(0x3F, 0xA3, 0x5B),
                            EventWhen::Any => Color32::from_rgb(0x2F, 0xA8, 0xC8),
                        };
                        let stroke = Stroke::new(1.5, color);
                        let x = edge - 7.5 - j.lane as f32 * LANE;
                        let down = j.to > j.from;
                        let head = |tip: Pos2, back: Vec2, side: Vec2| {
                            p.add(Shape::convex_polygon(vec![tip, tip + back + side, tip + back - side], color, Stroke::NONE));
                        };
                        if i == j.from {
                            let y = r.center().y + 5.0;
                            p.line_segment([pos2(edge, y), pos2(x, y)], stroke);
                            p.line_segment([pos2(x, y), pos2(x, if down { r.bottom() } else { r.top() })], stroke);
                            p.circle_filled(pos2(edge - 1.0, y), 2.0, color);
                        } else if i == j.to {
                            let y = r.center().y - 5.0;
                            p.line_segment([pos2(x, if down { r.top() } else { r.bottom() }), pos2(x, y)], stroke);
                            p.line_segment([pos2(x, y), pos2(edge - 4.0, y)], stroke);
                            head(pos2(edge, y), vec2(-5.0, 0.0), vec2(0.0, 3.5))
                        } else {
                            p.vline(x, r.y_range(), stroke);
                        }
                        if i + 1 == count && j.to >= count {
                            head(pos2(x, r.bottom()), vec2(0.0, -5.0), vec2(3.5, 0.0)) // vers la fin du patch : la flèche sort par le bas
                        }
                    }
                    let bin = Rect::from_center_size(pos2(r.right() - 17.0, r.center().y), Vec2::splat(24.0));
                    let trash = ui.interact(bin, row.id.with("trash"), Sense::click()).on_hover_text(tr!("Remove"));
                    trash.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{} {}", tr!("Remove"), i + 1)));
                    let color = if trash.hovered() { v.error_fg_color } else { v.weak_text_color() };
                    p.text(bin.center(), Align2::CENTER_CENTER, "🗑", FontId::proportional(15.0), color);
                    if trash.clicked() {
                        act = Some(Box::new(move |s| s.remove(i)));
                        continue;
                    }
                    if row.clicked() || row.secondary_clicked() || row.drag_started() {
                        self.row = Some(i);
                        if let Some(f) = ui.memory(|m| m.focused()) {
                            ui.memory_mut(|m| m.surrender_focus(f)) // les raccourcis vont à la liste
                        }
                    }
                    if row.drag_started() {
                        self.dragged = Some(i)
                    }
                    if row.double_clicked() {
                        act = Some(Box::new(move |s| s.edit(i)))
                    }
                    let row = if about.is_empty() || self.dragged.is_some() { row } else { row.on_hover_text(about) };
                    row.context_menu(|ui| {
                        self.module_menu(ui, true);
                        menu = true
                    });
                }
                if let Some(from) = self.dragged {
                    let (at, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
                    let gap = at.map_or(from, |p| ((p.y - top) / ROW).round().clamp(0.0, count as f32) as usize);
                    let y = top + gap as f32 * ROW;
                    ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(2.0, ui.visuals().selection.stroke.color));
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                    if !down {
                        self.dragged = None;
                        act = Some(Box::new(move |s| s.move_module(from, if gap > from { gap - 1 } else { gap })))
                    }
                }
            });
        });
        if let Some(act) = act {
            act(self)
        }
    }

    fn output(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.strong(tr!("Output"));
        group(ui, "Music", |ui| {
            let info = &self.document.project.info;
            let (path, mut on) = (info.music_path.clone(), !info.music.is_empty());
            ui.horizontal(|ui| {
                if ui.checkbox(&mut on, "").changed() {
                    if !on {
                        self.document.project.info.music.clear();
                        self.changed()
                    } else if path.is_empty() {
                        self.choose_music()
                    } else {
                        self.set_music(Path::new(&path))
                    }
                }
                read_only(
                    ui,
                    TextEdit::singleline(&mut path.as_str()).desired_width(ui.available_width() - 38.0).hint_text("*.xm  *.mod  *.s3m"),
                );
                if ui.button("...").on_hover_text(tr!("select a module")).clicked() {
                    self.choose_music()
                }
            });
            self.player.set_music(&ctx, &self.document.project.info.music);
            let step = self.player.ui(ui, &mut self.cx);
            if step != 0 {
                self.step_music(&ctx, step)
            }
        });
        group(ui, "Icon", |ui| {
            ui.horizontal(|ui| {
                let info = &self.document.project.info;
                if !info.icon.is_empty() {
                    self.icon.show(ui, Vec2::splat(24.0));
                }
                let mut path = info.icon_path.as_str();
                let edit = TextEdit::singleline(&mut path).desired_width(ui.available_width() - 72.0);
                read_only(ui, edit.hint_text(tr!("default icon")))
                    .on_hover_text(tr!("Windows: icon of the file and of the window. Linux: icon of the window only."));
                if ui.button("...").clicked() {
                    self.pick(Want::File, "Open", "icons", tr!(PICTURES).into(), |s, found| s.set_icon(&found[0]))
                }
                if ui.button("✖").on_hover_text(tr!("default icon")).clicked() {
                    self.document.project.info.icon.clear();
                    self.document.project.info.icon_path.clear();
                    self.changed()
                }
            })
        });
        let s = &mut self.cx.settings;
        let before = (s.linux, s.windows);
        group(ui, "create patch for", |ui| {
            for (on, name, platform) in
                [(&mut s.linux, "Linux x86-64", Platform::Linux), (&mut s.windows, "Windows x64 (*.exe)", Platform::Windows)]
            {
                let built = stub(platform).is_some();
                *on &= built;
                ui.add_enabled(built, Checkbox::new(on, name)).on_disabled_hover_text(tr!("The template of this platform was not built."));
            }
            check(ui, &mut s.protect, "Protect patch (Ed25519)").on_hover_text(tr!("Sign the patcher, mask and chain-encrypt its script, and quietly neutralize it under a debugger. The SHA-256 checksum is shown in Checks."));
            check(ui, &mut s.run_after, "run patcher after creation").on_hover_text(tr!("The Linux patcher, or the Windows one with Wine."))
        });
        group(ui, "Compress", |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut s.pack, "");
                let tip = format!(
                    "{}\n{}",
                    tr!("Command of an external packer; %s is the patcher."),
                    tr!("Smaller patchers, but antivirus programs often distrust packed files.")
                );
                text(ui, &mut s.packer).on_hover_text(tip)
            })
        });
        if before != (s.linux, s.windows) {
            self.inspect()
        }
    }

    /// Lignes affichées avant les patchs fabriqués.
    fn problems(&self) -> usize {
        let r = &self.review;
        r.errors.len() + r.warnings.len() + usize::from(r.errors.is_empty())
    }
    fn checks(&mut self, ui: &mut Ui) {
        ui.strong(tr!("Checks"));
        let mut edit = None;
        ScrollArea::vertical().id_salt("checks").auto_shrink(false).show(ui, |ui| {
            let v = ui.visuals().clone();
            let r = &self.review;
            let mut lines: Vec<(&str, Color32, String)> = vec![];
            lines.extend(r.errors.iter().map(|t| ("✖", v.error_fg_color, t.clone())));
            lines.extend(r.warnings.iter().map(|t| ("⚠", v.warn_fg_color, t.clone())));
            if r.errors.is_empty() {
                lines.push(("✔", Color32::from_rgb(70, 170, 90), tr!("Ready: the patch can be created (F9).").into()))
            }
            let problems = lines.len();
            lines.extend(self.journal.iter().map(|c| {
                let sum = if c.sha256.is_empty() { String::new() } else { format!("\nEd25519    SHA-256  {}", c.sha256) };
                ("💾", v.text_color(), c.label.clone() + &sum)
            }));
            for (i, (mark, color, text)) in lines.into_iter().enumerate() {
                let fill = if self.check == Some(i) { v.selection.bg_fill } else { Color32::TRANSPARENT };
                let shown = Frame::new().fill(fill).inner_margin(Margin::symmetric(4, 1)).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.colored_label(color, mark);
                        ui.add(Label::new(&text).wrap());
                        ui.take_available_width()
                    })
                });
                let mut r = shown.response.interact(Sense::click());
                if self.check == Some(i) && i == problems && self.journal.len() == 1 {
                    r.scroll_to_me(None)
                }
                if r.clicked() || r.secondary_clicked() {
                    self.check = Some(i)
                }
                if let Some(c) = i.checked_sub(problems).map(|k| &self.journal[k]) {
                    if r.double_clicked() {
                        open_folder(&c.path)
                    }
                    r = r.on_hover_text(tr!("Double-click: open its folder"));
                    if !c.sha256.is_empty() {
                        r.context_menu(|ui| {
                            if ui.button(tr!("Copy SHA-256")).clicked() {
                                ui.copy_text(c.sha256.clone())
                            }
                        });
                    }
                } else if let Some(n) = text.strip_prefix('#').and_then(|t| t.split(' ').next()?.parse::<usize>().ok()) {
                    if r.double_clicked() {
                        edit = Some(n - 1)
                    }
                    r.on_hover_text(tr!("Double-click: edit this module"));
                }
            }
        });
        if let Some(i) = edit {
            self.edit(i)
        }
    }

    fn center(&mut self, ui: &mut Ui, time: f64) {
        ui.add(Label::new(tr!("Click a text to change it. Drag a block to move it, its edges to resize it.")).wrap())
            .on_hover_text(tr!("Arrows: move   Del: hide   Alt: no snapping"));
        let alone = !self.busy();
        let below = 78.0;
        let place = vec2(ui.available_width(), (ui.available_height() - below).max(120.0));
        ui.allocate_ui(place, |ui| {
            ScrollArea::both()
                .id_salt("canvas")
                .auto_shrink(false)
                .show(ui, |ui| self.look.canvas_ui(ui, time, self.cx.settings.grid, alone))
        });
        self.absorb();
        ui.horizontal(|ui| {
            check(ui, &mut self.cx.settings.grid, "Grid (8 px)").on_hover_text(tr!("Hold Alt to disable snapping."));
            let mut zoom = (self.look.canvas.zoom * 100.0).round();
            let r = ui.add(DragValue::new(&mut zoom).range(50.0..=200.0).speed(1.0).suffix(" %")).on_hover_text("Zoom");
            if r.changed() {
                self.commit();
                self.look.canvas.zoom = zoom / 100.0
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(tr!("Export PNG...")).clicked() {
                    self.export_png()
                }
                if ui.button(tr!("Try preview")).clicked() {
                    self.commit();
                    let mut demo = Demo::new(&self.look.info);
                    self.windows.push(Box::new(move |_, ctx| demo.show(ctx)))
                }
            })
        });
        let info = &mut self.document.project.info;
        let before = (info.admin, info.loader);
        check(ui, &mut info.admin, "Run patch with administrator rights").on_hover_text(tr!("UAC on Windows, pkexec on Linux."));
        check(ui, &mut info.loader, "No window: run the script at once (loader)").on_hover_text(tr!(
            "For a [Loader] module. The arguments of the patcher go to the program,\nand a message only appears if something fails."
        ));
        if before != (info.admin, info.loader) {
            self.commit();
            self.changed()
        }
    }

    fn textures(&mut self, ctx: &Context) {
        let light = self.cx.settings.light;
        if self.themed == Some(light) {
            return;
        }
        self.themed = Some(light);
        style::apply(ctx, light);
        if self.start.is_none() {
            let side = (18.0 * ctx.pixels_per_point()).round() as u32 * 2;
            let svgs: [&[u8]; 4] = [
                include_bytes!("../../resources/studio-home.svg"),
                include_bytes!("../../resources/studio-new.svg"),
                include_bytes!("../../resources/studio-open.svg"),
                include_bytes!("../../resources/studio-save.svg"),
            ];
            for (p, svg) in self.icons.iter_mut().zip(svgs) {
                if let Some(i) = icon::render_svg(svg, side) {
                    p.put(ctx, color_image(&i), TextureOptions::LINEAR)
                }
            }
            if let Some(i) = icon::load_image(include_bytes!("../../resources/logo.png")) {
                self.logo.put(ctx, color_image(&i), TextureOptions::LINEAR)
            }
            self.look.set_info(&self.document.project.info);
            self.refresh();
            self.themed = Some(light)
        }
        if let Some(i) = icon::ico_image(&self.document.project.info.icon, 32) {
            self.icon.put(ctx, color_image(&i), TextureOptions::LINEAR)
        }
    }

    fn housekeeping(&mut self, ctx: &Context) {
        if let Some(at) = self.recovery {
            let now = Instant::now();
            if now >= at {
                self.recovery = None;
                self.document.update_recovery(&self.cx.folders);
                self.look.skins = skin_files(&self.cx.folders.skins())
            } else {
                ctx.request_repaint_after(at - now)
            }
        }
        if self.cx.settings != self.saved_settings && !ctx.input(|i| i.pointer.any_down()) {
            if self.cx.settings.french != french() {
                set_french(self.cx.settings.french);
                messages::set_language(if french() { messages::Language::French } else { messages::Language::English });
                self.inspect()
            }
            self.cx.settings.save(&self.cx.folders.settings());
            self.saved_settings = self.cx.settings.clone()
        }
        let name = self.document.path.as_ref().map_or(tr!("*New Project*").to_string(), |p| paths::file_name(p));
        let title = format!("Rustine - {name}{}", if self.document.dirty() { " *" } else { "" });
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.leaving {
            self.commit();
            if self.document.dirty() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                if !self.busy() {
                    let ctx = ctx.clone();
                    self.save_if_needed(move |s| {
                        s.leaving = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close)
                    })
                }
            }
        }
    }

    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.textures(&ctx);
        let now = ctx.input(|i| i.time);
        let time = now - *self.start.get_or_insert(now);
        self.look.animate(&ctx, time);
        let dropped = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect::<Vec<_>>());
        self.cx.dropped = dropped;
        if ctx.input(|i| i.pointer.any_pressed()) {
            self.document.end_gesture()
        }
        if !self.busy() && !ctx.any_popup_open() {
            let text = ctx.text_edit_focused();
            let list = !text && ctx.memory(|m| m.focused().is_none());
            for (c, pasted) in typed(&ctx, &self.cx.settings, text, list) {
                self.command(&ctx, c, &pasted)
            }
            if !self.cx.dropped.is_empty() {
                let p = self.cx.dropped.remove(0);
                self.open(&p)
            }
        }
        Panel::top("menus").show(ui, |ui| self.menus(ui));
        Panel::top("tools").show(ui, |ui| {
            ui.add_space(3.0);
            self.toolbar(ui);
            ui.add_space(3.0)
        });
        Panel::left("left").resizable(true).default_size(320.0).min_size(270.0).show(ui, |ui| {
            Panel::bottom("output").resizable(false).show(ui, |ui| self.output(ui));
            CentralPanel::default().show(ui, |ui| self.script(ui))
        });
        Panel::right("look").resizable(true).default_size(350.0).min_size(330.0).show(ui, |ui| {
            ui.strong(tr!("Look"));
            let (undo, redo) = (self.document.can_undo(), self.document.can_redo());
            let area = ScrollArea::vertical().id_salt("look").auto_shrink(false);
            let request = area.show(ui, |ui| self.look.panel(ui, undo, redo)).inner;
            self.absorb();
            if let Some(r) = request {
                self.request(r)
            }
        });
        Panel::bottom("checks").resizable(true).default_size(110.0).min_size(60.0).show(ui, |ui| self.checks(ui));
        CentralPanel::default().show(ui, |ui| self.center(ui, time));

        let mut windows = std::mem::take(&mut self.windows);
        windows.retain_mut(|w| !w(self, &ctx));
        windows.append(&mut self.windows);
        self.windows = windows;
        self.cx.show_alerts(&ctx);
        self.absorb();
        self.housekeeping(&ctx);
        let wait = if ctx.input(|i| i.focused) { 40 } else { 200 }; // l'aperçu est animé
        ctx.request_repaint_after(Duration::from_millis(wait))
    }
}

impl eframe::App for Studio {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.frame(ui)
    }
    /// Sélecteur de fichiers du système ouvert : la fenêtre ne réagit plus, comme avec un dialogue ordinaire.
    fn raw_input_hook(&mut self, _: &Context, input: &mut RawInput) {
        if self.cx.picking() {
            let wanted = |e: &Event| {
                matches!(
                    e,
                    Event::PointerGone
                        | Event::WindowFocused(_)
                        | Event::PointerButton { pressed: false, .. }
                        | Event::Key { pressed: false, .. }
                )
            };
            input.events.retain(wanted);
            input.dropped_files.clear()
        }
    }
    fn clear_color(&self, v: &Visuals) -> [f32; 4] {
        v.panel_fill.to_normalized_gamma_f32()
    }
}

// ---------------------------------------------------------------- petits dialogues

struct PreferencesForm {
    author: String,
    url: String,
    french: bool,
}
impl PreferencesForm {
    fn new(cx: &Cx) -> Self {
        Self { author: cx.settings.author.clone(), url: cx.settings.url.clone(), french: french() }
    }
}
impl Form<()> for PreferencesForm {
    fn title(&self) -> String {
        tr!("Preferences").into()
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        ui.label(tr!("default info of new projects"));
        row(ui, "Author", |ui| text(ui, &mut self.author));
        row(ui, "URL", |ui| text(ui, &mut self.url));
        row(ui, "Language", |ui| choice(ui, "language", &mut self.french, &[(false, "English"), (true, "Français")]));
    }
    fn check(&mut self, cx: &mut Cx) -> Check<()> {
        (cx.settings.author, cx.settings.url, cx.settings.french) = (self.author.clone(), self.url.clone(), self.french);
        Check::Done(())
    }
}

struct VersionsForm {
    all: Vec<(PathBuf, String, u64)>,
    selection: Selection,
    accept: bool,
}
impl VersionsForm {
    fn new(all: Vec<(PathBuf, std::time::SystemTime)>) -> Self {
        let line = |(p, t): (PathBuf, std::time::SystemTime)| {
            let (y, m, d, clock) = time::of(t);
            let size = p.metadata().map_or(0, |m| m.len());
            (p, format!("{y}-{m:02}-{d:02} {clock}"), size.div_ceil(1024))
        };
        let mut selection = Selection::default();
        selection.set(Some(0));
        Self { all: all.into_iter().map(line).collect(), selection, accept: false }
    }
}
impl Form<PathBuf> for VersionsForm {
    fn title(&self) -> String {
        tr!("Project versions...").into()
    }
    fn width(&self) -> f32 {
        440.0
    }
    fn save_label(&self) -> &'static str {
        "&OK"
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut Cx) {
        ui.label(tr!("Restore in the editor (undo available)"));
        let all = &self.all;
        let cell = |r: usize, c: usize| if c == 0 { all[r].1.clone() } else { format!("{} KB", all[r].2) };
        let e = table(ui, "versions", &[("Date", 2.0), ("Filesize", 1.0)], all.len(), &mut self.selection, false, 210.0, cell);
        self.accept |= e.open.is_some()
    }
    fn accepted(&self) -> bool {
        self.accept
    }
    fn check(&mut self, _: &mut Cx) -> Check<PathBuf> {
        self.selection.current.map_or(Check::Bad(String::new()), |i| Check::Done(self.all[i].0.clone()))
    }
}
