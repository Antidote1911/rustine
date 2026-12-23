//! Exécute les modules d'un projet.

mod files;
mod inspect;
mod loader;
mod registry;
mod restore;

use crate::Bytes;
use crate::binary::md5;
use crate::host::{FileTimes, Host, Level};
use crate::model::*;
use crate::{paths, payload, text};
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

const LEDGER: &str = ".rustine-added";
const ASIDE: &str = ".rustine-undo";
const TEMPORARY: &str = ".rustine-tmp";
const MAX_STEPS: usize = 100_000; // boucles faites avec [Event]
const MAX_NUMBER: usize = 1000;

#[derive(Clone, Default)]
pub struct RunOptions {
    /// Dossier du patch, ou /startupworkdir.
    pub base_dir: PathBuf,
    /// %rustine_cmd_var%
    pub cmd_var: String,
    pub cancel: Option<Arc<AtomicBool>>,
    /// Le patch, jamais donné par [Find Next File].
    pub this: Option<PathBuf>,
    /// Pour le programme de [Loader].
    pub arguments: Vec<String>,
    /// `run` n'écrit rien, ne lance rien, et finit par la liste des changements.
    pub simulate: bool,
    /// `run` ne refait pas un patch déjà appliqué, sauf s'il lance un programme.
    pub skip_applied: bool,
    /// Simulation sans les droits d'administrateur qu'aura le patch : ne pas vérifier l'accès.
    pub assume_writable: bool,
}

/// Changed : appliqué, mais des fichiers ont changé depuis. Unknown : non appliqué, ou impossible à dire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatchState {
    Unknown,
    Applied,
    Partial,
    Changed,
}

/// Réponses de l'utilisateur (dossier, fichier, export), par question. Une installation est l'ensemble des réponses
/// d'une exécution : la restauration et l'inspection la reprennent, si une seule convient.
type Answers = BTreeMap<String, String>;
type Shared = Rc<Bytes>;

/// Simulation : l'état d'un fichier touché, par-dessus le disque.
#[derive(Clone, Default)]
struct Virtual {
    path: PathBuf,
    present: bool,
    backup: bool,
    data: Shared,
    /// Le contenu est celui de ce fichier du disque.
    source: Option<PathBuf>,
}

/// Ce que le patch a créé, noté dans un fichier caché pour que la restauration n'enlève rien d'autre.
/// Chemins relatifs au dossier qui contient la note ; « . » : ce dossier lui-même.
#[derive(Clone, Default)]
struct Ledger {
    folders: BTreeSet<String>,
    files: BTreeSet<String>,
    dirty: bool,
}
impl Ledger {
    fn is_empty(&self) -> bool {
        self.folders.is_empty() && self.files.is_empty()
    }
}

struct Search {
    files: Vec<PathBuf>,
    next: usize,
}
/// Boucle de [Find Next File], répartie sur ses fichiers dans la progression.
struct Loop {
    find: usize,
    end: usize,
    file: usize,
    files: usize,
}

pub struct Engine<'a> {
    host: &'a dyn Host,
    project: &'a Project,
    opt: RunOptions,
    identity: Rc<OnceCell<String>>,
    vars: HashMap<String, String>,     // noms en minuscules
    chosen: HashMap<String, PathBuf>,  // cibles désignées par l'utilisateur
    located: HashMap<String, PathBuf>, // toutes les cibles trouvées, jokers compris
    asked_folder: Option<PathBuf>,     // choisi une fois pour tous les fichiers joints
    restoring: bool,

    answers: Answers,
    recalled: BTreeSet<String>,     // déjà reprises : une réponse qui ne convient plus est redemandée
    installs: Option<Vec<Answers>>, // lues à la première question
    exports: BTreeSet<PathBuf>,     // fichiers exportés là où l'utilisateur l'a choisi
    fresh: bool,                    // nouvelle réponse
    wrote: bool,

    // Restauration en cours : de quoi revenir en arrière. Les sauvegardes et les fichiers écartés ne sont effacés qu'à la fin.
    broken: bool,
    undone: bool,
    undo: Vec<Box<dyn FnOnce() -> bool + 'a>>, // à rejouer à l'envers
    aside: Vec<PathBuf>,
    spent: BTreeSet<PathBuf>, // sauvegardes déjà remises en place
    backed_up: BTreeSet<PathBuf>,
    last_dir: Option<PathBuf>,

    virtuals: BTreeMap<String, Virtual>,
    virtual_folders: BTreeMap<String, PathBuf>,
    actions: Vec<String>, // ce qui n'est pas simulé : programmes, registre, dates
    registry_changed: bool,

    // Inspection : voir inspect.rs
    already_applied: bool,
    inspecting: bool,
    originals: bool,
    abandoned: bool,
    origins: BTreeMap<String, Virtual>, // état d'origine des fichiers changés par le patch
    visited: BTreeSet<String>,
    assumed: BTreeSet<String>, // origine déduite d'un déplacement, pas une preuve
    already: usize,
    registry_pending: usize,
    inspected: u64, // octets lus

    times: HashMap<String, FileTimes>, // [File Time], noms en minuscules
    searches: HashMap<usize, Search>,
    at: usize,
    count: usize,
    doing: String,
    loop_: Option<Loop>,
    ledgers: BTreeMap<PathBuf, Ledger>,
    touched: BTreeSet<PathBuf>, // restauration : dossiers où le patch a écrit
}

fn lower(s: &str) -> String {
    s.to_ascii_lowercase()
}
fn has_wildcard(s: &str) -> bool {
    s.contains(['*', '?'])
}
fn key_of(p: &Path) -> String {
    let s = paths::text(&paths::canonical_or(p));
    if cfg!(windows) { lower(&s) } else { s } // un fichier simulé n'a pas de casse à retrouver sur le disque
}
fn add_write(p: &Path) -> bool {
    let Ok(meta) = p.metadata() else { return false };
    let mut perms = meta.permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        perms.set_mode(perms.mode() | 0o200);
    }
    #[cfg(not(unix))]
    perms.set_readonly(false);
    std::fs::set_permissions(p, perms).is_ok()
}
fn modified(p: &Path) -> Option<SystemTime> {
    p.metadata().and_then(|m| m.modified()).ok()
}
fn set_modified(p: &Path, t: Option<SystemTime>) {
    if let Some(t) = t {
        let _ = std::fs::set_times(p, std::fs::FileTimes::new().set_modified(t));
    }
}

impl<'a> Engine<'a> {
    pub fn new(host: &'a dyn Host, project: &'a Project, opt: RunOptions) -> Self {
        Self {
            host,
            project,
            opt,
            identity: Rc::default(),
            vars: HashMap::new(),
            chosen: HashMap::new(),
            located: HashMap::new(),
            asked_folder: None,
            restoring: false,
            answers: Answers::new(),
            recalled: BTreeSet::new(),
            installs: None,
            exports: BTreeSet::new(),
            fresh: false,
            wrote: false,
            broken: false,
            undone: false,
            undo: vec![],
            aside: vec![],
            spent: BTreeSet::new(),
            backed_up: BTreeSet::new(),
            last_dir: None,
            virtuals: BTreeMap::new(),
            virtual_folders: BTreeMap::new(),
            actions: vec![],
            registry_changed: false,
            already_applied: false,
            inspecting: false,
            originals: false,
            abandoned: false,
            origins: BTreeMap::new(),
            visited: BTreeSet::new(),
            assumed: BTreeSet::new(),
            already: 0,
            registry_pending: 0,
            inspected: 0,
            times: HashMap::new(),
            searches: HashMap::new(),
            at: 0,
            count: 0,
            doing: String::new(),
            loop_: None,
            ledgers: BTreeMap::new(),
            touched: BTreeSet::new(),
        }
    }

    /// Le dernier `run` n'avait rien à faire.
    pub fn already_applied(&self) -> bool {
        self.already_applied
    }
    /// La dernière restauration a échoué, et rien n'a changé.
    pub fn restore_undone(&self) -> bool {
        self.undone
    }

    fn info(&self, text: impl AsRef<str>) {
        self.host.log(Level::Info, text.as_ref())
    }
    fn good(&self, text: impl AsRef<str>) {
        self.host.log(Level::Good, text.as_ref())
    }
    fn fail(&self, text: impl AsRef<str>) -> bool {
        self.host.log(Level::Bad, text.as_ref());
        false
    }
    fn cancelled(&self) -> bool {
        self.opt.cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed))
    }

    /// Remplace les variables %nom% ; les inconnues sont laissées telles quelles.
    pub fn expand(&self, s: &str) -> String {
        let mut s = s.to_string();
        for _ in 0..5 {
            // une variable peut en contenir d'autres
            let mut o = String::new();
            let mut rest = s.as_str();
            let mut changed = false;
            while let Some(at) = rest.find('%') {
                o += &rest[..at];
                rest = &rest[at + 1..];
                let found = rest.split_once('%').and_then(|(name, next)| Some((self.variable(name)?, next)));
                match found {
                    Some((v, next)) => {
                        o += &v;
                        rest = next;
                        changed = true;
                    }
                    None => o.push('%'), // pas une variable : ce « % » est du texte
                }
            }
            o += rest;
            s = o;
            if !changed {
                break;
            }
        }
        s
    }
    fn variable(&self, name: &str) -> Option<String> {
        self.vars.get(&lower(name)).cloned().or_else(|| if name.is_empty() { None } else { self.host.env(name) })
    }
    /// La première %variable% sans valeur.
    fn unknown_variable(&self, s: &str) -> Option<String> {
        let mut rest = s;
        while let Some((_, after)) = rest.split_once('%') {
            let (name, next) = after.split_once('%')?;
            let plausible = !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || b"_()".contains(&c));
            if self.variable(name).is_some() {
                rest = next
            } else if plausible {
                return Some(name.into());
            } else {
                rest = after // « % » ordinaire
            }
        }
        None
    }

    // ---------------------------------------------------------------- progression

    fn begin(&mut self, index: usize, module: &Module) {
        (self.at, self.count) = (index, self.project.modules.len());
        let title = msg!(module.title());
        self.doing = title.strip_prefix('[').and_then(|t| t.strip_suffix(']')).unwrap_or(&title).into();
        if let Some(l) = &mut self.loop_ {
            if index >= l.find {
                l.end = l.end.max(index)
            }
            if index == l.find {
                l.file = (l.file + 1).min(l.files) // retour en tête : tour suivant
            }
        }
        self.progress(0.0, "");
    }
    fn progress(&self, inner: f64, detail: &str) {
        if self.count == 0 {
            return;
        }
        let mut position = self.at as f64 + inner.clamp(0.0, 1.0);
        if let Some(l) = self.loop_.as_ref().filter(|l| (l.find..=l.end).contains(&self.at)) {
            // un tour de boucle par fichier trouvé
            let (first, span) = (l.find as f64, (l.end - l.find + 1) as f64);
            position = first + span * (l.file as f64 + (position - first) / span) / l.files as f64;
        }
        let fraction = (position / self.count as f64).clamp(0.0, 1.0);
        if detail.is_empty() {
            self.host.progress(fraction, &self.doing)
        } else {
            self.host.progress(fraction, &format!("{}: {detail}", self.doing))
        }
    }

    // ---------------------------------------------------------------- mémoire des réponses

    fn identity(&self) -> &str {
        self.identity.get_or_init(|| md5(&payload::serialize_parts(&PatchInfo::default(), &self.project.modules)))
    }
    fn load_installs(&self) -> Vec<Answers> {
        let mut all: Vec<Answers> = vec![];
        for line in self.host.recall(self.identity()).unwrap_or_default().lines() {
            if line == "[install]" {
                all.push(Answers::new())
            } else if let (Some(last), Some((question, path))) = (all.last_mut(), line.split_once('\t')) {
                last.insert(question.into(), path.into());
            }
        }
        all
    }
    fn save_installs(&self, all: &[Answers]) {
        const MOST: usize = 20;
        let mut text = String::new();
        for install in &all[all.len().saturating_sub(MOST)..] {
            text += "[install]\n";
            for (question, path) in install {
                text += &format!("{question}\t{path}\n")
            }
        }
        self.host.remember(self.identity(), &text);
    }

    fn recalled(&mut self, question: &str) -> Option<String> {
        if !self.restoring && !self.inspecting {
            return None;
        }
        if self.installs.is_none() {
            self.installs = Some(self.load_installs())
        }
        let usable = |install: &&Answers| {
            install.iter().all(|(q, path)| {
                let p = Path::new(path);
                self.answers.get(q).is_none_or(|given| given == path)
                    && if q.starts_with("folder") { p.is_dir() } else { paths::parent(p).is_dir() }
            })
        };
        let mut candidates = self.installs.iter().flatten().filter(usable);
        let only = candidates.next()?;
        if candidates.next().is_some() {
            return None; // plusieurs copies patchées : à l'utilisateur de dire laquelle
        }
        let path = only.get(question)?.clone();
        if !self.recalled.insert(question.into()) {
            return None;
        }
        self.info(msg!("Chosen when patching: {1}", path));
        self.answers.insert(question.into(), path.clone());
        Some(path)
    }
    fn answer(&mut self, question: &str, ask: impl FnOnce(&dyn Host) -> Option<String>) -> Option<String> {
        if let Some(known) = self.recalled(question) {
            return Some(known);
        }
        let given = ask(self.host)?;
        let path = std::path::absolute(&given).map_or(given, |p| paths::text(&paths::normal(&p)));
        if !question.contains(['\n', '\t']) && !path.contains(['\n', '\t']) {
            self.answers.insert(question.into(), path.clone()); // sinon : pas mémorisable
        }
        self.fresh = true;
        Some(path)
    }

    // ---------------------------------------------------------------- exécution

    /// Vrai si tout a réussi. Un échec suivi d'un [Event] est considéré comme traité, sauf s'il arrête le patch.
    pub fn run(&mut self) -> bool {
        let ok = self.run_modules();
        if !self.opt.simulate && !self.answers.is_empty() && (self.wrote || self.already_applied) {
            let mut all = self.load_installs();
            let includes = |i: &Answers| self.answers.iter().all(|(q, p)| i.get(q) == Some(p));
            if self.already_applied && all.iter().any(includes) {
                return ok; // déjà notée, avec toutes ses réponses
            }
            all.retain(|i| *i != self.answers);
            all.push(self.answers.clone());
            self.save_installs(&all);
        }
        ok
    }

    fn launches(&self) -> bool {
        self.project.modules.iter().any(|m| match m {
            Module::Loader(_) => true,
            Module::AttachedFile(a) => a.execute,
            _ => false,
        })
    }
    fn applied(&self) -> bool {
        self.opt.skip_applied && !self.launches() && self.inspect_with(Some(&self.answers)) == PatchState::Applied
    }
    fn nothing_to_do(&mut self) -> bool {
        self.already_applied = true;
        self.loop_ = None;
        self.good(msg!("Patch already applied."));
        self.host.progress(1.0, "");
        true
    }

    fn run_modules(&mut self) -> bool {
        self.already_applied = false;
        if self.applied() {
            return self.nothing_to_do();
        }
        self.vars.insert("rustine_cmd_var".into(), self.opt.cmd_var.clone());
        let modules = &self.project.modules;
        let (mut ok, mut last, mut steps, mut i) = (true, true, 0, 0);
        while i < modules.len() && !self.abandoned {
            if self.cancelled() {
                return self.fail(msg!("Cancelled."));
            }
            if steps > MAX_STEPS {
                return self.fail(msg!("Endless loop in the patch script - stopped."));
            }
            steps += 1;
            if let Module::Event(e) = &modules[i] {
                let hit = e.when == EventWhen::Any || (e.when == EventWhen::Succeeds) == last;
                if hit && e.stop {
                    ok &= last;
                    self.info(msg!("Stopped by the patch script."));
                    break;
                }
                i = if hit { event_destination(e, i, modules.len()) } else { i + 1 };
                continue;
            }
            self.info(msg!(modules[i].title()));
            self.begin(i, &modules[i]);
            let result = self.exec(&modules[i]);
            if modules[i].neutral() {
                i += 1;
                continue;
            }
            last = result;
            self.flush_ledgers();
            if std::mem::take(&mut self.fresh) && !self.wrote && self.applied() {
                return self.nothing_to_do(); // on sait maintenant où regarder
            }
            let next = modules[i + 1..].iter().find(|m| !m.neutral());
            ok &= last || matches!(next, Some(Module::Event(_)));
            i += 1;
        }
        self.loop_ = None;
        if self.opt.simulate && !self.inspecting {
            self.report()
        }
        self.host.progress(1.0, "");
        ok
    }

    fn exec(&mut self, m: &Module) -> bool {
        match m {
            Module::RegistryPaths(m) => self.registry_paths(m),
            Module::RegistryCheck(m) => self.registry_check(m),
            Module::RegistryPatch(m) => self.registry_patch(m),
            Module::OffsetPatch(m) => self.offset_patch(m),
            Module::SnrPatch(m) => self.search_replace(m),
            Module::TextPatch(m) => self.text_patch(m),
            Module::FileCheck(m) => self.file_check(m),
            Module::AttachedFile(m) => self.attached_file(m),
            Module::Event(_) => true,
            Module::DeleteFile(m) => self.delete_file(m),
            Module::MoveFile(m) => self.move_file(m),
            Module::FileTime(m) => self.file_time(m),
            Module::FindNextFile(m) => self.find_next_file(m),
            Module::LogMessage(m) => {
                self.info(if m.resolve_env { self.expand(&m.text) } else { m.text.clone() });
                true
            }
            Module::WindowsCheck(m) => self.windows_check(m),
            Module::Loader(m) => self.loader(m),
            Module::SetFolder(m) => self.set_folder(m),
            Module::AttachedFolder(m) => self.attached_folder(m),
        }
    }

    fn windows_check(&mut self, m: &WindowsCheck) -> bool {
        let Some(v) = self.host.windows_version() else { return self.fail(msg!("This is not Windows.")) };
        let name = WINDOWS_VERSIONS.iter().rfind(|w| v.build >= w.1).map_or("Windows", |w| w.0);
        let next = WINDOWS_VERSIONS.iter().find(|w| w.1 > m.build).map_or(u32::MAX, |w| w.1); // premier build de la version suivante
        let (arch, server) = (if v.arm64 { "arm64" } else { "x64" }, if v.server { ", server" } else { "" });
        self.info(format!("{name} ({}.{}.{}, {arch}{server})", v.major, v.minor, v.build));
        if (m.version != VersionMatch::AtMost && v.build < m.build) || (m.version != VersionMatch::AtLeast && v.build >= next) {
            return self.fail(msg!("Wrong Windows version."));
        }
        if m.edition != WindowsEdition::Any && v.server != (m.edition == WindowsEdition::Server) {
            return self.fail(msg!("Wrong Windows edition."));
        }
        if m.arch != WindowsArch::Any && v.arm64 != (m.arch == WindowsArch::Arm64) {
            return self.fail(msg!("Wrong processor architecture."));
        }
        self.good(msg!("Windows version OK"));
        true
    }

    // ---------------------------------------------------------------- cibles et dossiers

    fn resolve(&self, name: &str) -> PathBuf {
        let mut s = paths::native(&self.expand(name));
        if !cfg!(windows)
            && let Some(rest) = s.strip_prefix("~/")
            && let Some(home) = self.host.env("HOME")
        {
            s = format!("{home}/{rest}")
        }
        self.opt.base_dir.join(s) // un chemin absolu remplace le dossier
    }

    /// Sans question ni message.
    fn find(&mut self, name: &str) -> Option<PathBuf> {
        if has_wildcard(name) {
            return None;
        }
        let expanded = self.expand(name);
        if let Some(c) = self.chosen.get(&expanded) {
            return Some(c.clone());
        }
        let p = self.resolve(name);
        if self.is_file(&p) {
            return Some(p);
        }
        // Cible relative : aussi à côté du dernier fichier modifié.
        let beside = self.last_dir.as_ref()?.join(paths::native(&expanded));
        (!Path::new(&expanded).is_absolute() && self.is_file(&beside)).then_some(beside)
    }

    fn locate(&mut self, name: &str, ask: bool) -> Option<PathBuf> {
        let expanded = self.expand(name);
        if let Some(p) = self.find(name) {
            self.located.insert(expanded, p.clone());
            return Some(p);
        }
        if ask {
            let wild = has_wildcard(name);
            if !wild {
                self.info(msg!("File not found: {1} - please select it.", expanded))
            }
            let question = if wild { format!("file {} {expanded}", self.at) } else { format!("file {expanded}") };
            let short = paths::file_name(Path::new(&paths::native(&expanded)));
            if let Some(picked) = self.answer(&question, |h| h.pick_file(&short)) {
                let p = PathBuf::from(picked);
                if self.is_file(&p) {
                    if !wild {
                        self.chosen.insert(expanded.clone(), p.clone());
                    }
                    self.located.insert(expanded, p.clone());
                    return Some(p);
                }
            }
            self.answers.remove(&question);
        }
        self.fail(msg!("File not found: {1}", expanded));
        None
    }

    /// Le dossier d'une cible, même si elle a été déplacée ou supprimée entre-temps.
    fn folder_of(&mut self, target: &str) -> Option<PathBuf> {
        if let Some(l) = self.located.get(&self.expand(target)) {
            return Some(paths::parent(l));
        }
        if self.restoring && !has_wildcard(target) && self.find(target).is_none() {
            let p = self.resolve(target);
            if self.latest_backup(&p).is_some() {
                return Some(paths::parent(&p));
            }
        }
        self.locate(target, true).map(|p| paths::parent(&p))
    }

    fn destination(&mut self, path: &str, to: Destination, base: &str, known: KnownFolder) -> Option<PathBuf> {
        if let Some(v) = [path, base].into_iter().find_map(|s| self.unknown_variable(s)) {
            self.fail(msg!("Unknown variable: %{1}%", v));
            return None;
        }
        let folder = match to {
            Destination::Path => return Some(self.resolve(path)),
            Destination::Patcher => self.opt.base_dir.clone(),
            Destination::Target => self.folder_of(base)?,
            Destination::Known => match self.host.known_folder(known) {
                Some(f) => f,
                None => {
                    self.fail(msg!("This system folder was not found."));
                    return None;
                }
            },
            Destination::Variable => match self.vars.get(&lower(base)).filter(|v| !v.is_empty()) {
                Some(v) => self.resolve(v),
                None => {
                    self.fail(msg!("No folder was found for %{1}%.", base));
                    return None;
                }
            },
            Destination::Ask => match &self.asked_folder {
                Some(f) => f.clone(),
                None => {
                    let title = if self.restoring {
                        msg!("Select the folder where the files were installed")
                    } else {
                        msg!("Select the destination folder")
                    };
                    let Some(picked) = self.answer("folder", |h| h.pick_folder(&title)) else {
                        self.fail(msg!("No folder selected."));
                        return None;
                    };
                    self.asked_folder.insert(picked.into()).clone()
                }
            },
        };
        let s = paths::native(&self.expand(path));
        Some(paths::normal(&folder.join(paths::relative_part(Path::new(&s)))))
    }

    fn set_last(&mut self, p: &Path) {
        let dir = paths::parent(p);
        self.vars.insert("rustine_last_file".into(), paths::text(p));
        self.vars.insert("rustine_last_path".into(), paths::text(&dir));
        self.last_dir = Some(dir);
    }

    fn set_folder(&mut self, m: &SetFolder) -> bool {
        for e in &m.entries {
            if let Some(p) = self.folder_candidate(e)
                && self.accept_folder(m, &p)
            {
                return true;
            }
        }
        let name = lower(&m.variable);
        let question = format!("folder {name}");
        let contains = self.expand(&m.contains);
        for _ in 0..if m.ask { 3 } else { 0 } {
            let title = if contains.is_empty() {
                msg!("Select the folder: {1}", m.variable)
            } else {
                msg!("Select the folder that contains {1}", contains)
            };
            let Some(picked) = self.answer(&question, |h| h.pick_folder(&title)) else { break };
            if self.accept_folder(m, Path::new(&picked)) {
                return true;
            }
            self.fail(if contains.is_empty() { msg!("Not a folder: {1}", picked) } else { msg!("{1} is not in {2}", contains, picked) });
        }
        self.vars.remove(&name);
        self.answers.remove(&question);
        self.fail(msg!("Folder not found: {1}", m.variable))
    }
    fn accept_folder(&mut self, m: &SetFolder, p: &Path) -> bool {
        let p: PathBuf = paths::normal(p).components().collect(); // sans « / » final
        if !self.is_folder(&p) {
            return false;
        }
        if !m.contains.is_empty() {
            let mark = p.join(paths::relative_part(Path::new(&paths::native(&self.expand(&m.contains)))));
            // Supprimé par le patch : c'est bien le bon dossier.
            if !self.exists(&mark) && !(self.restoring && self.latest_backup(&mark).is_some()) {
                return false;
            }
        }
        self.vars.insert(lower(&m.variable), paths::text(&p));
        self.good(format!("{} = {}", m.variable, p.display()));
        true
    }
    fn folder_candidate(&mut self, e: &FolderEntry) -> Option<PathBuf> {
        if [&e.path, &e.value, &e.subfolder].into_iter().any(|s| self.unknown_variable(s).is_some()) {
            return None;
        }
        let folder = if e.from == FolderFrom::Known {
            self.host.known_folder(e.known)?
        } else {
            let mut s = e.path.clone();
            if e.from == FolderFrom::Registry {
                if !self.host.registry() {
                    return None;
                }
                s = self.host.reg_read(&self.expand(&e.path), &self.expand(&e.value), e.reg64)?.text().replace('"', "");
                if let Some((file, icon)) = s.rsplit_once(',')
                    && icon.bytes().all(|c| c == b'-' || c.is_ascii_digit())
                {
                    s = file.into() // « app.exe,0 » : numéro d'icône
                }
            }
            if s.is_empty() {
                return None;
            }
            match self.find(&s) {
                Some(file) => paths::parent(&file),
                None => self.resolve(&s),
            }
        };
        if e.subfolder.is_empty() {
            return Some(folder);
        }
        Some(folder.join(paths::relative_part(Path::new(&paths::native(&self.expand(&e.subfolder))))))
    }

    /// À chaque passage, le fichier suivant.
    fn find_next_file(&mut self, m: &FindNextFile) -> bool {
        let at = self.at;
        if !self.searches.contains_key(&at) {
            // liste faite une fois : les fichiers créés ensuite n'y entrent pas
            let files = self.list_files(m, self.originals);
            self.info(msg!("{1} file(s) found.", files.len()));
            self.searches.insert(at, Search { files, next: 0 });
        }
        let s = self.searches.get_mut(&at).expect("vient d'être ajoutée");
        let Some(file) = s.files.get(s.next).cloned() else {
            self.info(msg!("No more files."));
            self.loop_ = None;
            return false;
        };
        let (index, files) = (s.next, s.files.len());
        s.next += 1;
        if self.loop_.as_ref().is_none_or(|l| l.find != at) {
            self.loop_ = Some(Loop { find: at, end: at, file: 0, files })
        }
        if let Some(l) = &mut self.loop_ {
            l.file = index
        }
        self.progress(0.0, &paths::file_name(&file));
        let name = paths::text(&file);
        self.good(&name);
        self.vars.insert(lower(&m.variable), name);
        true
    }

    /// `backups` : pour la restauration, un fichier supprimé dont il reste la sauvegarde compte aussi.
    fn list_files(&mut self, m: &FindNextFile, backups: bool) -> Vec<PathBuf> {
        let dir = if m.folder.is_empty() { self.opt.base_dir.clone() } else { self.resolve(&m.folder) };
        let mut pattern = self.expand(&m.name);
        if pattern == "*.*" {
            pattern = "*".into() // sens de Windows
        }
        let want_backups = lower(&pattern).contains(".bak");
        let mut found = vec![];
        self.walk(&dir, m.subfolders, &mut found);
        if self.opt.simulate {
            found.retain(|p| self.is_file(p))
        }
        let root = paths::canonical_or(&dir);
        for v in self.virtuals.values().filter(|v| v.present && !v.path.exists()) {
            // fichiers ajoutés par la simulation
            let rel = paths::relative_to(&v.path, &root);
            if paths::inside(&rel) && rel != "." && (m.subfolders || !rel.contains('/')) {
                found.push(dir.join(rel))
            }
        }
        let this = self.opt.this.as_deref().map(paths::canonical_or);
        let mut out = BTreeSet::new();
        for mut p in found {
            let ext = p.extension().map(|e| lower(&e.to_string_lossy())).unwrap_or_default();
            if p.file_name().is_some_and(|n| n == LEDGER) || ext.starts_with(&ASIDE[1..]) {
                continue;
            }
            let bak = ext.strip_prefix("bak").is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()));
            if bak && !want_backups {
                // nos sauvegardes ne sont pas des cibles
                if !backups {
                    continue;
                }
                p.set_extension("");
            }
            if self.originals && !self.is_file(&p) {
                continue; // supprimé par un module précédent
            }
            if text::matches_whole(&paths::file_name(&p), &pattern, !cfg!(windows), true, true)
                && this.as_ref().is_none_or(|t| paths::canonical_or(&p) != *t)
            {
                out.insert(p);
            }
        }
        out.into_iter().collect()
    }
    /// Un dossier illisible est ignoré ; un lien vers un dossier n'est pas suivi.
    fn walk(&self, dir: &Path, subfolders: bool, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if self.cancelled() {
                return;
            }
            let p = e.path();
            if subfolders && e.file_type().is_ok_and(|t| t.is_dir()) {
                self.walk(&p, true, out)
            } else if p.is_file() {
                out.push(p)
            }
        }
    }
}
