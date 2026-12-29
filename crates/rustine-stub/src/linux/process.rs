//! Programme lancé par [Loader] : suivi avec ptrace, mémoire écrite par /proc/<pid>/mem.
//! ptrace n'accepte que le fil qui a créé le processus : tout se passe dans celui du moteur.

use super::text;
use rustine_core::host::{Launch, LiveProcess, Loaded};
use rustine_core::text::split_quoted;
use rustine_core::{msg, paths};
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::FileExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

type Pid = libc::pid_t;

struct LinuxProcess {
    pid: Pid,
    memory: Option<File>,
    dead: bool,
    released: bool,
    /// Adresse, et octet d'origine.
    breakpoint: Option<(u64, u8)>,
}

enum Stop {
    Entry,
    Asked,
    /// Arrêté par ce signal, à lui transmettre en le relançant.
    Other(i32),
    Dead,
}

/// musl et glibc ne déclarent pas les requêtes de ptrace avec le même type.
#[cfg(target_env = "musl")]
type Request = libc::c_int;
#[cfg(not(target_env = "musl"))]
type Request = libc::c_uint;

fn ptrace(request: Request, pid: Pid, data: usize) -> i64 {
    unsafe { libc::ptrace(request, pid, null_mut::<libc::c_void>(), data as *mut libc::c_void) }
}
/// `None` : rien à signaler (avec WNOHANG).
fn wait_for(pid: Pid, flags: i32) -> io::Result<Option<i32>> {
    loop {
        let mut status = 0;
        match unsafe { libc::waitpid(pid, &mut status, flags) } {
            0 => return Ok(None),
            r if r > 0 => return Ok(Some(status)),
            _ => {
                let e = io::Error::last_os_error();
                if e.kind() != io::ErrorKind::Interrupted {
                    return Err(e);
                }
            }
        }
    }
}

impl LinuxProcess {
    fn proc(&self, what: &str) -> String {
        format!("/proc/{}/{what}", self.pid)
    }

    /// Après exec() : avance jusqu'au point d'entrée du programme. L'éditeur de liens a alors chargé les bibliothèques.
    fn begin(&mut self) -> Result<(), String> {
        match wait_for(self.pid, 0) {
            Ok(Some(st)) if libc::WIFSTOPPED(st) => {}
            Ok(_) => {
                self.dead = true;
                return Err(msg!("ended at once"));
            }
            Err(e) => {
                self.dead = true;
                return Err(text(e));
            }
        }
        ptrace(libc::PTRACE_SETOPTIONS, self.pid, libc::PTRACE_O_TRACEEXEC as usize);
        self.open_memory();
        let mut old = [0];
        // Sans point d'arrêt, on cherchera en marche.
        let Some(entry) = self.entry_point() else { return Ok(()) };
        if !self.read(entry, &mut old) || !self.write(entry, &[0xCC]) {
            return Ok(());
        }
        self.breakpoint = Some((entry, old[0]));
        if !self.run(5000) {
            return Err(msg!("ended at once"));
        }
        self.remove_breakpoint(); // jamais atteint
        Ok(())
    }

    /// À refaire après chaque exec : le fichier reste lié à l'ancienne mémoire.
    fn open_memory(&mut self) {
        self.memory = File::options().read(true).write(true).open(self.proc("mem")).ok()
    }

    fn entry_point(&self) -> Option<u64> {
        let mut id = [0; 5];
        File::open(self.proc("exe")).ok()?.read_exact(&mut id).ok()?;
        let word = if id[4] == 1 { 4 } else { 8 };
        let values = fs::read(self.proc("auxv")).ok()?;
        let values: Vec<u64> = values.chunks_exact(word).map(|c| c.iter().rev().fold(0, |v, &b| v << 8 | u64::from(b))).collect();
        values.as_chunks::<2>().0.iter().find(|p| p[0] == libc::AT_ENTRY).map(|p| p[1])
    }

    fn remove_breakpoint(&mut self) {
        if let Some((at, old)) = self.breakpoint.take() {
            self.write(at, &[old]);
        }
    }

    /// Traite un arrêt du programme.
    fn classify(&mut self, status: i32) -> Stop {
        if !libc::WIFSTOPPED(status) {
            self.dead = true;
            return Stop::Dead;
        }
        if status >> 16 == libc::PTRACE_EVENT_EXEC {
            // Il en lance un autre à sa place.
            self.breakpoint = None;
            self.open_memory();
            return Stop::Other(0);
        }
        let signal = libc::WSTOPSIG(status);
        if signal == libc::SIGSTOP {
            return Stop::Asked;
        }
        if let (libc::SIGTRAP, Some((at, _))) = (signal, self.breakpoint) {
            let mut regs: libc::user_regs_struct = unsafe { std::mem::zeroed() };
            unsafe { libc::ptrace(libc::PTRACE_GETREGS, self.pid, null_mut::<libc::c_void>(), &raw mut regs) };
            if regs.rip == at + 1 {
                regs.rip = at;
                unsafe { libc::ptrace(libc::PTRACE_SETREGS, self.pid, null_mut::<libc::c_void>(), &raw const regs) };
                self.remove_breakpoint();
                return Stop::Entry;
            }
        }
        Stop::Other(signal)
    }

    /// Relance le programme, au plus `ms` millisecondes ou jusqu'au point d'entrée ; il est arrêté au retour.
    fn run(&mut self, ms: u64) -> bool {
        let end = Instant::now() + Duration::from_millis(ms);
        ptrace(libc::PTRACE_CONT, self.pid, 0);
        let mut asked = false;
        loop {
            if !asked && Instant::now() >= end {
                unsafe { libc::syscall(libc::SYS_tgkill, self.pid, self.pid, libc::SIGSTOP) };
                asked = true
            }
            let status = match wait_for(self.pid, if asked { 0 } else { libc::WNOHANG }) {
                Ok(Some(s)) => s,
                Ok(None) => {
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                }
                Err(_) => {
                    self.dead = true;
                    return false;
                }
            };
            match self.classify(status) {
                Stop::Dead => return false,
                Stop::Asked if asked => return true,
                Stop::Entry if !asked => return true,
                Stop::Entry | Stop::Asked => ptrace(libc::PTRACE_CONT, self.pid, 0),
                Stop::Other(signal) => ptrace(libc::PTRACE_CONT, self.pid, signal as usize),
            };
        }
    }
}

impl LiveProcess for LinuxProcess {
    fn modules(&mut self) -> Vec<Loaded> {
        let exe = fs::read_link(self.proc("exe")).unwrap_or_default();
        let exe = paths::text(&exe);
        let name = |p: &str| p.rsplit('/').next().unwrap_or_default().to_string();
        let mut out = vec![Loaded { name: name(&exe), main: true, base: 0, regions: vec![] }];
        let maps = fs::read(self.proc("maps")).unwrap_or_default();
        for line in String::from_utf8_lossy(&maps).lines() {
            // « début-fin droits décalage périphérique inode   chemin »
            let mut f = line.splitn(6, ' ');
            let (Some(range), Some(rights)) = (f.next(), f.next()) else { continue };
            let path = f.nth(3).unwrap_or_default().trim_start();
            let Some((from, to)) = range.split_once('-') else { continue };
            let (Ok(from), Ok(to)) = (u64::from_str_radix(from, 16), u64::from_str_radix(to, 16)) else { continue };
            let (main, file) = (path == exe, path.starts_with('/'));
            // Code décompressé en mémoire : sans fichier, rattaché au programme.
            let anonymous = !file && rights.as_bytes().get(2) == Some(&b'x') && !path.starts_with("[v");
            let at = if main || anonymous {
                0
            } else if file {
                let name = name(path);
                out.iter().skip(1).position(|l| l.name == name).map(|i| i + 1).unwrap_or_else(|| {
                    out.push(Loaded { name, main: false, base: from, regions: vec![] });
                    out.len() - 1
                })
            } else {
                continue;
            };
            if main && out[0].base == 0 {
                out[0].base = from
            }
            if rights.starts_with('r') {
                out[at].regions.push((from, to - from))
            }
        }
        out
    }
    fn read(&mut self, at: u64, out: &mut [u8]) -> bool {
        self.memory.as_ref().is_some_and(|m| m.read_exact_at(out, at).is_ok())
    }
    /// Passe outre les protections.
    fn write(&mut self, at: u64, data: &[u8]) -> bool {
        self.memory.as_ref().is_some_and(|m| m.write_all_at(data, at).is_ok())
    }
    fn step(&mut self, ms: u64) -> bool {
        !self.dead && self.run(ms)
    }
    fn release(&mut self) {
        if !self.dead && !std::mem::replace(&mut self.released, true) {
            ptrace(libc::PTRACE_DETACH, self.pid, 0);
        }
    }
    fn wait(&mut self) {
        if !std::mem::replace(&mut self.dead, true) {
            let _ = wait_for(self.pid, 0);
        }
    }
}
impl Drop for LinuxProcess {
    fn drop(&mut self) {
        self.release()
    }
}

fn is_elf(p: &Path) -> bool {
    let mut magic = [0; 4];
    File::open(p).and_then(|mut f| f.read_exact(&mut magic)).is_ok() && &magic == b"\x7fELF"
}

pub fn launch(what: &Launch) -> Result<Box<dyn LiveProcess>, String> {
    let p = std::path::absolute(what.path).map_err(text)?;
    if !is_elf(&p) {
        return Err(msg!("not a Linux program (ELF)"));
    }
    let mut c = Command::new(&p);
    c.args(split_quoted(what.parameters)).args(what.extra).current_dir(paths::parent(&p));
    let wait = what.wait;
    unsafe {
        c.pre_exec(move || {
            if !wait {
                libc::setsid();
            }
            if ptrace(libc::PTRACE_TRACEME, 0, 0) == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
        })
    };
    let child = c.spawn().map_err(text)?;
    let mut process = LinuxProcess { pid: child.id() as Pid, memory: None, dead: false, released: false, breakpoint: None };
    process.begin()?;
    Ok(Box::new(process))
}
