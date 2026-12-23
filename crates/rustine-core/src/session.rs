//! L'utilisateur de la session, même si le patch tourne en root (sudo, pkexec).
#![cfg(unix)]

use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

#[derive(Clone, Debug, Default)]
pub struct User {
    pub uid: u32,
    pub gid: u32,
    /// Vide si inconnu.
    pub home: PathBuf,
}

pub fn is_root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

pub fn user() -> User {
    let number = |name| std::env::var(name).ok()?.parse().ok();
    let own = unsafe { libc::getuid() };
    let mut u = User { uid: own, gid: unsafe { libc::getgid() }, home: PathBuf::new() };
    if own == 0
        && let Some(id) = number("SUDO_UID").or_else(|| number("PKEXEC_UID"))
    {
        (u.uid, u.gid) = (id, number("SUDO_GID").unwrap_or(id))
    }
    // Lecture directe : getpwuid() n'est pas fiable dans un binaire statique.
    let accounts = std::fs::read("/etc/passwd").unwrap_or_default();
    let home = String::from_utf8_lossy(&accounts).lines().find_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        (f.len() >= 6 && f[2].parse() == Ok(u.uid)).then(|| f[5].to_string())
    });
    u.home = match home.filter(|h| !h.is_empty()) {
        Some(h) => h.into(),
        None if u.uid == own => std::env::var_os("HOME").unwrap_or_default().into(),
        None => PathBuf::new(),
    };
    u
}

/// Lancé en root, ce programme (son, sélecteur de fichiers, navigateur) tournera pour l'utilisateur de la session.
pub fn as_user(c: &mut Command) -> &mut Command {
    let u = user();
    if is_root() && u.uid != 0 {
        c.env("XDG_RUNTIME_DIR", format!("/run/user/{}", u.uid)).uid(u.uid).gid(u.gid);
        if !u.home.as_os_str().is_empty() {
            c.env("HOME", &u.home);
        }
    }
    c
}

/// Le programme s'arrêtera avec le fil qui le lance.
pub fn dies_with_us(c: &mut Command, signal: i32) -> &mut Command {
    // prctl est le seul appel fait entre fork et exec, et après le changement d'utilisateur, qui l'annulerait.
    unsafe {
        c.pre_exec(move || {
            libc::prctl(libc::PR_SET_PDEATHSIG, signal);
            Ok(())
        })
    }
}
