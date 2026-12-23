use crate::{Choice, Pick};
use rustine_core::{msg, paths, session};
use std::io::{ErrorKind, Read};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

/// kdialog ou zenity, à côté du patch, qui reste vivant.
#[derive(Default)]
pub struct Chooser {
    running: Option<(Child, ChildStdout)>,
    out: Vec<u8>,
}

impl Chooser {
    pub fn new(_owner: isize) -> Self {
        Self::default()
    }

    /// `name` : fichier proposé ou filtre ; pour un dossier, le titre.
    pub fn open(&mut self, what: Pick, name: &str, dir: &Path) {
        self.cancel();
        let start = if what == Pick::Save { paths::text(&dir.join(name)) } else { paths::text(dir) + "/" };
        let title = match what {
            Pick::Folder => name.into(),
            Pick::Save => msg!("Export {1}", name),
            Pick::File => msg!("Select {1}", name),
        };
        let filter = if what == Pick::File && name.contains(['*', '?']) { name } else { "*" };
        let kdialog = || {
            let mut c = Command::new("kdialog");
            c.args(["--title", &title]);
            match what {
                Pick::Folder => c.args(["--getexistingdirectory", &start]),
                Pick::Save => c.args(["--getsavefilename", &start, filter]),
                Pick::File => c.args(["--getopenfilename", &start, filter]),
            };
            c
        };
        let zenity = || {
            let mut c = Command::new("zenity");
            c.args(["--file-selection", &format!("--title={title}"), &format!("--filename={start}")]);
            match what {
                Pick::Folder => c.arg("--directory"),
                Pick::Save => c.args([&format!("--file-filter={filter}"), "--save"]),
                Pick::File => c.arg(format!("--file-filter={filter}")),
            };
            c
        };
        let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("KDE"));
        let order = if kde { [kdialog(), zenity()] } else { [zenity(), kdialog()] };
        for mut c in order {
            session::dies_with_us(session::as_user(c.stdout(Stdio::piped()).stderr(Stdio::null())), libc::SIGTERM);
            let Ok(mut child) = c.spawn() else { continue };
            let pipe = child.stdout.take().unwrap();
            unsafe { libc::fcntl(pipe.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) };
            self.running = Some((child, pipe));
            return;
        }
    }

    /// `None` : l'utilisateur choisit encore.
    pub fn poll(&mut self) -> Option<Choice> {
        let Some((_, pipe)) = &mut self.running else { return Some(Choice::Missing) };
        match pipe.read_to_end(&mut self.out) {
            Err(e) if e.kind() == ErrorKind::WouldBlock => return None,
            _ => {}
        }
        if let Some((mut child, _)) = self.running.take() {
            let _ = child.wait();
        }
        let out = String::from_utf8_lossy(&std::mem::take(&mut self.out)).into_owned();
        let chosen = out.strip_suffix('\n').unwrap_or(&out);
        Some(if chosen.is_empty() { Choice::Cancelled } else { Choice::Chosen(chosen.into()) })
    }

    pub fn cancel(&mut self) {
        self.out.clear();
        if let Some((mut child, _)) = self.running.take() {
            unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
            let _ = child.wait();
        }
    }
}
impl Drop for Chooser {
    fn drop(&mut self) {
        self.cancel()
    }
}
