//! La fenêtre du patch. Le moteur tourne dans son propre fil et lui parle par des canaux : si elle disparaît, les questions
//! restent sans réponse et il s'arrête.

use crate::window::{Event, Look, Window};
use rustine_core::engine::{Engine, PatchState, RunOptions};
use rustine_core::host::Level;
use rustine_core::model::Project;
use rustine_core::msg;
use rustine_music::{Music, Output};
use rustine_render::{Id, Prompt, View};
use rustine_stub::host::{Interface, SystemHost};
use rustine_stub::system::{self, Chooser};
use rustine_stub::{Choice, Pick, journal, results};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::{JoinHandle, sleep, spawn};
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
pub struct Options {
    pub run: RunOptions,
    pub mute: bool,
    /// /log : écrit à la fin de chaque exécution.
    pub log_file: Option<PathBuf>,
}

enum Ask {
    Pick(Pick),
    Overwrite,
    Input,
}
enum Message {
    Log(Level, String),
    Progress(f64, String),
    Ask(Ask, String),
}
type Answer = Option<String>;

struct Talk {
    out: Sender<Message>,
    answers: Receiver<Answer>,
}
impl Talk {
    fn ask(&self, what: Ask, text: &str) -> Answer {
        self.out.send(Message::Ask(what, text.into())).ok()?;
        self.answers.recv().ok()?
    }
}
impl Interface for Talk {
    fn log(&self, level: Level, text: &str) {
        let _ = self.out.send(Message::Log(level, text.into()));
    }
    fn progress(&self, fraction: f64, operation: &str) {
        let _ = self.out.send(Message::Progress(fraction, operation.into()));
    }
    fn pick_file(&self, name: &str) -> Answer {
        self.ask(Ask::Pick(Pick::File), name)
    }
    fn pick_save(&self, name: &str) -> Answer {
        self.ask(Ask::Pick(Pick::Save), name)
    }
    fn pick_folder(&self, title: &str) -> Answer {
        self.ask(Ask::Pick(Pick::Folder), title)
    }
    fn confirm_overwrite(&self, path: &str) -> bool {
        self.ask(Ask::Overwrite, path).is_some()
    }
    fn input(&self, question: &str) -> Answer {
        self.ask(Ask::Input, question)
    }
}

/// Pour chercher l'état du patch : ni journal, ni question.
struct Mute;
impl Interface for Mute {
    fn log(&self, _: Level, _: &str) {}
}

struct Inspection {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<PatchState>,
}
struct Work {
    thread: JoinHandle<bool>,
    messages: Receiver<Message>,
    answers: Sender<Answer>,
    restore: bool,
}

/// À qui donner le fichier choisi.
enum Choosing {
    Engine,
    /// Le journal ; sans sélecteur, il ira ici.
    Journal(PathBuf),
}

struct Gui {
    project: Arc<Project>,
    opt: Options,
    window: Window,
    view: View,
    music: Option<Arc<Music>>,
    chooser: Chooser,
    choosing: Option<Choosing>,
    cancel: Arc<AtomicBool>,
    inspection: Option<Inspection>,
    work: Option<Work>,
    /// Journal entier, sans coupures de lignes.
    report: String,
    ok: bool,
    quit: bool,
}

/// La fenêtre, jusqu'à sa fermeture : résultat de la dernière exécution. `None` : elle n'a pas pu s'ouvrir.
pub fn run(project: Project, opt: Options) -> Option<bool> {
    let info = &project.info;
    let mut view = View::new(info);
    let (width, height) = view.size();
    let title = if info.caption.is_empty() { "Patch" } else { &info.caption };
    let window = Window::open(&Look { width, height, title, drag: (width - 84, view.drag_height()), icon: &info.icon })?;
    let music = Music::new(&info.music).map(Arc::new);
    let output = music.clone().and_then(|m| {
        m.enable(!opt.mute);
        Output::start(m)
    });
    view.simulate = opt.run.simulate;
    let mut gui = Gui {
        project: Arc::new(project),
        chooser: Chooser::new(window.owner()),
        opt,
        window,
        view,
        music,
        choosing: None,
        cancel: Arc::default(),
        inspection: None,
        work: None,
        report: String::new(),
        ok: false,
        quit: false,
    };
    gui.inspect();
    let start = Instant::now();
    let (mut events, mut step) = (vec![], u128::MAX);
    while !gui.quit && gui.window.poll(&mut events) {
        events.drain(..).for_each(|e| gui.handle(e));
        gui.update();
        let now = start.elapsed();
        gui.view.time = now.as_secs_f64();
        if std::mem::replace(&mut step, now.as_millis() / 25) != step {
            gui.draw()
        }
        sleep(Duration::from_millis(15))
    }
    drop(output);
    gui.finish();
    Some(gui.ok)
}

impl Gui {
    // ---------------------------------------------------------------- moteur

    /// Cherche l'état du patch, sans bloquer la fenêtre.
    fn inspect(&mut self) {
        let stop = Arc::new(AtomicBool::new(false));
        let options = RunOptions { cancel: Some(stop.clone()), simulate: false, ..self.opt.run.clone() };
        let project = self.project.clone();
        let thread = spawn(move || Engine::new(&SystemHost(Mute), &project, options).inspect());
        self.inspection = Some(Inspection { stop, thread })
    }

    fn start(&mut self, restore: bool) {
        if self.work.is_some() {
            return;
        }
        let inspection = self.inspection.take();
        if let Some(i) = &inspection {
            i.stop.store(true, Ordering::Relaxed)
        }
        if matches!(self.choosing, Some(Choosing::Journal(_))) {
            self.choosing = None;
            self.chooser.cancel()
        }
        self.report = journal::header(&self.project.info);
        self.view.begin();
        self.view.running = true;
        let ((out, messages), (answers, replies)) = (channel(), channel());
        let options = RunOptions { cancel: Some(self.cancel.clone()), skip_applied: true, ..self.opt.run.clone() };
        let project = self.project.clone();
        let thread = spawn(move || {
            if let Some(i) = inspection {
                let _ = i.thread.join();
            }
            let host = SystemHost(Talk { out, answers: replies });
            let simulate = options.simulate;
            let mut engine = Engine::new(&host, &project, options);
            let (ok, result) = if restore {
                let ok = engine.restore();
                (ok, results::restored(ok, engine.restore_undone()))
            } else {
                let ok = engine.run();
                (ok, results::patched(simulate, ok, engine.already_applied()))
            };
            host.0.log(if ok { Level::Good } else { Level::Bad }, &result);
            ok
        });
        self.work = Some(Work { thread, messages, answers, restore })
    }

    fn reply(&mut self, a: Answer) {
        self.view.prompt = None;
        if let Some(w) = &self.work {
            let _ = w.answers.send(a);
        }
    }

    fn log(&mut self, level: Level, text: &str) {
        self.report += &(journal::line(level, text) + "\n");
        self.view.push_log(level, text)
    }

    /// Nouvelles du moteur et du sélecteur de fichiers.
    fn update(&mut self) {
        while let Some(w) = &self.work {
            match w.messages.try_recv() {
                Ok(Message::Log(level, text)) => self.log(level, &text),
                Ok(Message::Progress(fraction, operation)) => (self.view.progress, self.view.operation) = (fraction, operation),
                Ok(Message::Ask(Ask::Overwrite, path)) => self.view.prompt = Some(Prompt::Overwrite(path)),
                Ok(Message::Ask(Ask::Input, question)) => self.view.prompt = Some(Prompt::Input(question, String::new())),
                Ok(Message::Ask(Ask::Pick(what), name)) => {
                    self.chooser.open(what, &name, &self.opt.run.base_dir);
                    self.choosing = Some(Choosing::Engine)
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.finished();
                    self.inspect();
                    if let Some(p) = self.opt.log_file.clone() {
                        self.save_report(&p)
                    }
                }
            }
        }
        if let Some(i) = self.inspection.take_if(|i| i.thread.is_finished()) {
            let state = i.thread.join().unwrap_or(PatchState::Unknown);
            self.view.set_state(&results::state(state), state == PatchState::Applied)
        }
        if self.choosing.is_some()
            && let Some(choice) = self.chooser.poll()
        {
            match (self.choosing.take(), choice) {
                (Some(Choosing::Engine), Choice::Chosen(p)) => self.reply(Some(p)),
                (Some(Choosing::Engine), choice) => {
                    if choice == Choice::Missing {
                        let help = msg!("Install kdialog or zenity to select a file or a folder, or copy this patch next to it.");
                        self.log(Level::Bad, &help)
                    }
                    self.reply(None)
                }
                (Some(Choosing::Journal(_)), Choice::Chosen(p)) => self.save_report(Path::new(&p)),
                (Some(Choosing::Journal(p)), Choice::Missing) => self.save_report(&p),
                _ => {}
            }
        }
    }

    fn finished(&mut self) {
        if let Some(w) = self.work.take() {
            self.ok = w.thread.join().unwrap_or_else(|panic| {
                let text = panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()));
                self.log(Level::Bad, &msg!("Error: {1}", text.unwrap_or_default()));
                false
            });
            self.view.running = false;
            self.view.ok = self.ok;
            self.view.done = self.ok && !w.restore && !self.opt.run.simulate; // après un échec, on peut réessayer
            self.view.progress = 1.0
        }
    }

    /// Écran perdu pendant une exécution : le moteur s'arrête proprement, et le journal est gardé.
    fn finish(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.chooser.cancel();
        if let Some(mut w) = self.work.take() {
            w.answers = channel().0; // plus de réponses
            for m in w.messages.iter() {
                if let Message::Log(level, text) = m {
                    self.report += &(journal::line(level, &text) + "\n")
                }
            }
            self.ok = w.thread.join().unwrap_or(false);
            if let Some(p) = &self.opt.log_file {
                let _ = journal::save(p, &self.report);
            }
        }
        if let Some(i) = self.inspection.take() {
            i.stop.store(true, Ordering::Relaxed);
            let _ = i.thread.join();
        }
    }

    // ---------------------------------------------------------------- utilisateur

    fn save_report(&mut self, p: &Path) {
        let name = p.display().to_string();
        match journal::save(p, &self.report) {
            Ok(()) => self.view.push_log(Level::Info, &msg!("Log saved: {1}", name)),
            Err(_) => self.view.push_log(Level::Bad, &msg!("Can't write {1}: {2}", name, msg!("access denied or disk full"))),
        }
    }

    fn click(&mut self, id: Id) {
        match id {
            Id::Close | Id::Exit => self.quit = self.work.is_none(), // jamais au milieu d'une écriture
            Id::Minimize => self.window.minimize(),
            Id::Music => {
                if let Some(m) = &self.music {
                    m.enable(!m.enabled())
                }
            }
            Id::Patch => self.start(false),
            Id::Restore => self.view.confirm_restore = self.work.is_none() && !self.opt.run.simulate,
            Id::About => self.view.about = true,
            Id::Url => system::open_url(&self.project.info.url),
            Id::ShowInfo | Id::ShowLog => self.view.show_tab(id == Id::ShowLog),
            Id::CopyLog if self.window.set_clipboard(&self.report) => self.view.copied_at = self.view.time,
            // Trop long pour le presse-papiers, ou refusé.
            Id::CopyLog | Id::SaveLog => {
                if self.work.is_none() && self.choosing.is_none() {
                    let p = journal::place(&self.opt.run.base_dir);
                    let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    self.chooser.open(Pick::Save, &name, p.parent().unwrap_or(Path::new("")));
                    self.choosing = Some(Choosing::Journal(p))
                }
            }
            Id::Ok => {
                if self.view.about {
                    self.view.about = false
                } else if std::mem::take(&mut self.view.confirm_restore) {
                    self.start(true)
                } else {
                    let typed = match self.view.prompt.take() {
                        Some(Prompt::Input(_, typed)) => typed,
                        _ => String::new(),
                    };
                    self.reply(Some(typed))
                }
            }
            Id::Cancel => {
                if !std::mem::take(&mut self.view.confirm_restore) {
                    self.reply(None)
                }
            }
        }
    }

    fn handle(&mut self, e: Event) {
        let v = &mut self.view;
        match e {
            Event::Close => self.click(Id::Close),
            Event::Down(x, y) => {
                v.mouse = (x, y);
                v.press()
            }
            Event::Up(x, y) => {
                v.mouse = (x, y);
                if let Some(id) = v.release() {
                    self.click(id)
                }
            }
            Event::Move(x, y) => v.mouse = (x, y),
            Event::Leave => v.mouse = (-1, -1),
            Event::Wheel(by) => {
                if !v.overlay() {
                    v.scroll_by(-3 * by)
                }
            }
            Event::Text('\r') if v.overlay() => self.click(Id::Ok),
            Event::Text('\u{1b}') if v.about => v.about = false,
            Event::Text('\u{1b}') if v.overlay() => self.click(Id::Cancel),
            Event::Text('\u{1b}') => self.click(Id::Exit),
            Event::Text(c) => {
                if let Some(Prompt::Input(_, typed)) = v.prompt.as_mut().filter(|_| !v.about && !v.confirm_restore) {
                    if c == '\u{8}' {
                        typed.pop();
                    } else if !c.is_control() {
                        typed.push(c)
                    }
                }
            }
        }
    }

    fn draw(&mut self) {
        self.view.advance();
        if let Some(m) = &self.music {
            self.view.music = Some(m.enabled());
            self.view.scope = m.scope()
        }
        self.view.draw();
        self.window.present(self.view.pixels())
    }
}
