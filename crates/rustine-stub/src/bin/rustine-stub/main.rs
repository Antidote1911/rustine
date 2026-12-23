//! Un patch : lit le projet ajouté à la fin de son propre exécutable et l'exécute.
//!
//! - `/silent` : sans fenêtre ni question ; code de sortie 0 si tout a réussi
//! - `/restore` : remet les fichiers d'origine (avec `/silent`)
//! - `/overwrite` : écrase les fichiers existants (avec `/silent`)
//! - `/startupworkdir <d>` : dossier de départ, à la place de celui du patch
//! - `/setvar <v>` : valeur de %rustine_cmd_var%
//! - `/simulate` : montre ce que le patch ferait, sans rien écrire
//! - `/log <f>` : enregistre le journal
//! - `/console` : questions dans le terminal (Linux)
//! - `/mute` : démarre sans musique
//!
//! Chaque option s'écrit aussi avec « -- ».
//! Projet « sans fenêtre » (loader) : aucune option, tous les arguments vont au programme lancé.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod gui;
mod window;

use rustine_core::engine::{Engine, RunOptions};
use rustine_core::host::Level;
use rustine_core::messages::set_language;
use rustine_core::model::Project;
use rustine_core::protect::{self, Key};
use rustine_core::{msg, paths, payload};
use rustine_stub::host::{Interface, SystemHost};
use rustine_stub::{journal, results, system};
use std::cell::RefCell;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

/// Le studio y écrit la clé publique d'un patch protégé, avant de compresser le modèle.
#[used]
static KEY: Key = protect::SLOT;

/// Sans l'erreur fatale de `println!` si la sortie est fermée.
fn say(text: &str) {
    let _ = std::io::stdout().write_all(text.as_bytes()).and_then(|()| std::io::stdout().flush());
}

fn load() -> Result<Project, String> {
    // Lu en mémoire : le compilateur ne doit pas supposer la valeur d'origine.
    let key = unsafe { std::ptr::read_volatile(&raw const KEY) };
    // Un seul accès au fichier : rien ne peut changer entre le contrôle et l'utilisation.
    let file = std::fs::read(if cfg!(windows) { system::self_path() } else { "/proc/self/exe".into() }).unwrap_or_default();
    if !protect::is_signed(&key) {
        let project = payload::deserialize_embedded(&file, None);
        return project.ok_or_else(|| msg!("This is the Rustine patch template: it contains no patch data."));
    }
    let project = protect::verified(&key, &file).and_then(|f| payload::deserialize_embedded(f, Some(&|d| protect::decrypt(&key, d))));
    let mut project = project.ok_or_else(|| msg!("Patch integrity check failed. The file is damaged or has been modified."))?;
    // Un curieux avec un débogueur voit un patch normal, mais au script vide.
    if system::being_debugged() {
        project.modules.clear()
    }
    Ok(project)
}

struct Console {
    ask: bool,
    overwrite: bool,
    /// Tout le journal, pour /log.
    report: RefCell<String>,
}
impl Console {
    fn new(ask: bool, overwrite: bool) -> Self {
        Self { ask, overwrite, report: RefCell::default() }
    }
    fn read(&self, prompt: &str) -> Option<String> {
        if !self.ask {
            return None;
        }
        say(prompt);
        let mut s = String::new();
        std::io::stdin().read_line(&mut s).ok()?;
        Some(s.trim_end_matches(['\n', '\r']).to_string()).filter(|s| !s.is_empty())
    }
    /// Oui, dans l'une des langues du patch : yes, oui, ja, sí.
    fn agrees(&self, prompt: &str) -> bool {
        self.read(prompt).is_some_and(|a| ["y", "o", "j", "s"].contains(&&*a.to_ascii_lowercase()))
    }
}
impl Interface for Console {
    fn log(&self, level: Level, text: &str) {
        let line = journal::line(level, text) + "\n";
        say(&line);
        *self.report.borrow_mut() += &line
    }
    fn pick_file(&self, name: &str) -> Option<String> {
        self.read(&msg!("Path of {1}: ", name))
    }
    fn pick_save(&self, name: &str) -> Option<String> {
        self.read(&msg!("Export {1} to: ", name))
    }
    fn pick_folder(&self, title: &str) -> Option<String> {
        std::path::absolute(self.read(&format!("{title}: "))?).ok().map(|p| paths::text(&p))
    }
    fn input(&self, question: &str) -> Option<String> {
        self.read(&format!("{question} "))
    }
    fn confirm_overwrite(&self, path: &str) -> bool {
        self.overwrite || self.agrees(&msg!("Overwrite {1} ? [y/N] ", path))
    }
}

/// Loader : silencieux, sauf en cas d'échec.
#[derive(Default)]
struct Errors(RefCell<Vec<String>>);
impl Interface for Errors {
    fn log(&self, level: Level, text: &str) {
        if level == Level::Bad {
            self.0.borrow_mut().push(text.into())
        }
    }
}

fn run_loader(project: &Project, run: RunOptions) -> ExitCode {
    let host = SystemHost(Errors::default());
    if Engine::new(&host, project, run).run() {
        return ExitCode::SUCCESS;
    }
    let errors = host.0.0.take();
    let errors = if errors.is_empty() { msg!("Failed.") } else { errors.join("\n") };
    system::message_box(&format!("{}\n\n{errors}", project.info.caption));
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    set_language(rustine_render::labels::system_language());
    let args = system::arguments();
    let (mut restore, mut silent, mut overwrite, mut console) = (false, false, false, false);
    let mut opt = gui::Options::default();
    let this = system::self_path();
    opt.run.base_dir = paths::parent(&this);
    opt.run.this = Some(this);
    let mut start_folder = None;
    let mut forwarded = args.clone();
    let mut i = 0;
    while i < args.len() {
        let value = args.get(i + 1);
        let option = args[i].strip_prefix("--").or_else(|| args[i].strip_prefix('/'));
        match (option, value) {
            (Some("silent"), _) => silent = true,
            (Some("restore"), _) => restore = true,
            (Some("overwrite"), _) => overwrite = true,
            (Some("console"), _) => console = true,
            (Some("simulate"), _) => opt.run.simulate = true,
            (Some("mute"), _) => opt.mute = true,
            (Some("startupworkdir"), Some(v)) => start_folder = Some(v.clone()),
            (Some("setvar"), Some(v)) => opt.run.cmd_var = v.clone(),
            (Some("log"), Some(v)) => {
                let p = std::path::absolute(v).unwrap_or_else(|_| v.into());
                forwarded[i + 1] = paths::text(&p); // pkexec change de dossier
                opt.log_file = Some(p)
            }
            _ => {}
        }
        if matches!(option, Some("startupworkdir" | "setvar" | "log")) {
            i += 1
        }
        i += 1
    }
    if silent {
        system::attach_console()
    }
    let refuse = |text: &str, quiet: bool| {
        if quiet {
            say(&format!("{text}\n"))
        } else {
            system::message_box(text)
        }
        ExitCode::FAILURE
    };
    let project = match load() {
        Ok(p) => p,
        Err(e) => return refuse(&e, silent || console),
    };
    let info = &project.info;
    if opt.run.simulate && restore {
        return refuse(&msg!("Restore can't be simulated."), silent || console);
    }
    if info.admin && !system::is_admin() {
        opt.run.assume_writable = true;
        if !opt.run.simulate {
            return match system::relaunch_as_admin(if info.loader { &args } else { &forwarded }) {
                Some(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
                None => refuse(&msg!("This patch needs administrator rights."), silent),
            };
        }
    }
    if info.loader && !opt.run.simulate {
        opt.run.arguments = args;
        return run_loader(&project, opt.run);
    }
    if let Some(d) = start_folder {
        let host = SystemHost(Console::new(false, false));
        let d = Engine::new(&host, &project, RunOptions::default()).expand(&d);
        opt.run.base_dir = std::path::absolute(&d).unwrap_or(d.into())
    }
    if silent || console {
        return run_console(&project, opt, restore, !silent, overwrite);
    }
    match gui::run(project.clone(), opt.clone()) {
        Some(ok) => ExitCode::from(u8::from(!ok)),
        None if cfg!(windows) => refuse(&msg!("Can't open the patch window."), false),
        None => run_console(&project, opt, restore, true, overwrite),
    }
}

fn run_console(project: &Project, opt: gui::Options, restore: bool, ask: bool, overwrite: bool) -> ExitCode {
    let info = &project.info;
    let host = SystemHost(Console::new(ask, overwrite));
    let simulate = opt.run.simulate;
    let mut engine = Engine::new(&host, project, RunOptions { skip_applied: true, ..opt.run });
    if ask && !simulate {
        let state = results::state(engine.inspect());
        let texts = [format!("{}\n{}", info.caption, info.application), info.release_info.clone(), state];
        say(&texts.into_iter().filter(|t| !t.is_empty()).map(|t| t + "\n\n").collect::<String>());
        let question = if restore { msg!("Restore the original files? [y/N] ") } else { msg!("Apply this patch? [y/N] ") };
        if !host.0.agrees(&question) {
            return ExitCode::FAILURE;
        }
    }
    let (ok, result) = if restore {
        let ok = engine.restore();
        (ok, results::restored(ok, engine.restore_undone()))
    } else {
        let ok = engine.run();
        (ok, results::patched(simulate, ok, engine.already_applied()))
    };
    say(&format!("{result}\n"));
    if let Some(p) = &opt.log_file
        && !save(p, &format!("{}{}{result}\n", journal::header(info), host.0.report.borrow()))
    {
        say(&format!("{}\n", msg!("Can't write {1}: {2}", paths::text(p), msg!("access denied or disk full"))))
    }
    ExitCode::from(u8::from(!ok))
}
fn save(p: &Path, text: &str) -> bool {
    journal::save(p, text).is_ok()
}
