mod chooser;
mod process;

pub use chooser::Chooser;
pub use process::launch;
use rustine_core::host::{FileTimes, SystemVersion};
use rustine_core::model::{FileAttributes, KnownFolder};
use rustine_core::msg;
use rustine_core::regfile::{RegOp, RegValue};
pub use rustine_core::session::is_root as is_admin;
use rustine_core::text::split_quoted;
use rustine_core::{paths, session};
use std::ffi::CString;
use std::fs::{self, OpenOptions, Permissions};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, chown, fchown};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Le texte de l'erreur, sans le « (os error 2) » de Rust.
fn text(e: io::Error) -> String {
    let s = e.to_string();
    s.split(" (os error").next().unwrap_or_default().into()
}

fn c_path(p: &Path) -> Result<CString, String> {
    CString::new(p.as_os_str().as_bytes()).map_err(|e| e.to_string())
}

pub fn env(name: &str) -> Option<String> {
    let v = std::env::var_os(name).map(|v| v.to_string_lossy().into_owned());
    v.or_else(|| matches!(name, "temp" | "TEMP" | "tmp" | "TMP").then(|| "/tmp".into()))
}

/// `XDG_DOCUMENTS_DIR="$HOME/Documents"` dans ~/.config/user-dirs.dirs
fn user_dir(home: &Path, config: &Path, key: &str, fallback: &str) -> PathBuf {
    let dirs = fs::read(config.join("user-dirs.dirs")).unwrap_or_default();
    let prefix = format!("XDG_{key}_DIR=\"");
    let found = String::from_utf8_lossy(&dirs).lines().find_map(|l| {
        let v = l.strip_prefix(&prefix)?.rsplit_once('"')?.0;
        match v.strip_prefix("$HOME") {
            Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
            None => v.starts_with('/').then(|| v.into()),
        }
    });
    found.unwrap_or_else(|| home.join(fallback))
}

pub fn known_folder(folder: KnownFolder) -> Option<PathBuf> {
    match folder {
        KnownFolder::Programs => return Some("/opt".into()),
        KnownFolder::Temp => return Some(std::env::var_os("TMPDIR").map_or("/tmp".into(), PathBuf::from)),
        _ => {}
    }
    // Avec sudo ou pkexec : les dossiers de l'utilisateur, pas ceux de root.
    let user = session::user();
    let own = user.uid == unsafe { libc::getuid() };
    let var = |n: &str| std::env::var_os(n).filter(|v| own && !v.is_empty()).map(PathBuf::from);
    let home = var("HOME").unwrap_or(user.home);
    if home.as_os_str().is_empty() {
        return None;
    }
    let xdg = |n: &str, fallback: &str| var(n).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(fallback));
    let config = xdg("XDG_CONFIG_HOME", ".config");
    Some(match folder {
        KnownFolder::Home => home,
        KnownFolder::Config => config,
        KnownFolder::Data => xdg("XDG_DATA_HOME", ".local/share"),
        KnownFolder::Documents => user_dir(&home, &config, "DOCUMENTS", "Documents"),
        KnownFolder::Desktop => user_dir(&home, &config, "DESKTOP", "Desktop"),
        KnownFolder::Downloads => user_dir(&home, &config, "DOWNLOAD", "Downloads"),
        _ => return None,
    })
}

pub fn reg_key_exists(_: &str, _: bool) -> bool {
    false
}
pub fn reg_read(_: &str, _: &str, _: bool) -> Option<RegValue> {
    None
}
pub fn reg_apply(_: &RegOp, _: bool) -> Result<(), String> {
    Err(msg!("no registry"))
}
pub fn windows_version() -> Option<SystemVersion> {
    None
}

pub fn set_attributes(p: &Path, a: &FileAttributes) -> Result<(), String> {
    let change = || -> io::Result<()> {
        let old = fs::metadata(p)?.mode() & 0o7777;
        let mode = if a.executable { old | 0o111 } else { old };
        let mode = if a.readonly { mode & !0o222 } else { mode };
        if mode == old { Ok(()) } else { fs::set_permissions(p, Permissions::from_mode(mode)) }
    };
    change().map_err(text)
}

pub fn can_write_in(dir: &Path) -> bool {
    c_path(dir).is_ok_and(|d| unsafe { libc::faccessat(libc::AT_FDCWD, d.as_ptr(), libc::W_OK | libc::X_OK, libc::AT_EACCESS) == 0 })
}

pub fn adopt(p: &Path) {
    let Ok(parent) = fs::metadata(paths::parent(p)) else { return };
    if !is_admin() || parent.uid() == 0 {
        return;
    }
    // L'utilisateur contrôle ce dossier : ne suivre aucun lien, et ne pas donner un fichier qui a un autre nom ailleurs.
    let Ok(f) = OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(p) else { return };
    if f.metadata().is_ok_and(|m| m.is_dir() || m.is_file() && m.nlink() == 1) {
        let _ = fchown(&f, Some(parent.uid()), Some(parent.gid())); // au mieux
    }
}

/// Le programme survivra à celui-ci et à son terminal.
fn detached(c: &mut Command) -> &mut Command {
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        })
    }
}
fn spawn_detached(c: &mut Command) -> io::Result<()> {
    let mut child = detached(c).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

pub fn execute(p: &Path, parameters: &str, wait: bool) -> Result<(), String> {
    let p = std::path::absolute(p).map_err(text)?;
    let mut c = Command::new(&p);
    c.args(split_quoted(parameters));
    let dir = paths::parent(&p);
    if dir.is_dir() {
        c.current_dir(dir);
    }
    if wait { c.status().map(drop) } else { spawn_detached(&mut c) }.map_err(text)
}

/// rename() marche aussi pour un programme en cours d'exécution : `used` est inutile ici.
pub fn replace_file(source: &Path, target: &Path, _used: bool) -> Result<(), String> {
    let replace = || -> io::Result<()> {
        let t = fs::metadata(target)?;
        let s = fs::metadata(source)?;
        if (t.uid(), t.gid()) != (s.uid(), s.gid()) {
            let _ = chown(source, Some(t.uid()), Some(t.gid())); // au mieux
        }
        fs::set_permissions(source, Permissions::from_mode(t.mode() & 0o7777))?;
        fs::rename(source, target)
    };
    replace().map_err(text)
}

const SECOND: i64 = 1_000_000_000;

pub fn read_times(p: &Path) -> Result<FileTimes, String> {
    let m = fs::metadata(p).map_err(text)?;
    Ok(FileTimes { created: 0, accessed: m.atime() * SECOND + m.atime_nsec(), modified: m.mtime() * SECOND + m.mtime_nsec() })
}

/// La date de création ne se change pas sous Linux.
pub fn write_times(p: &Path, t: &FileTimes, [_, accessed, modified]: [bool; 3]) -> Result<(), String> {
    let spec = |ns: i64, set| libc::timespec {
        tv_sec: ns.div_euclid(SECOND),
        tv_nsec: if set { ns.rem_euclid(SECOND) } else { libc::UTIME_OMIT },
    };
    let times = [spec(t.accessed, accessed), spec(t.modified, modified)];
    let p = c_path(p)?;
    if unsafe { libc::utimensat(libc::AT_FDCWD, p.as_ptr(), times.as_ptr(), 0) } == 0 {
        Ok(())
    } else {
        Err(text(io::Error::last_os_error()))
    }
}

/// Année, mois, jour, heure, minute, seconde.
pub fn local_time() -> [u32; 6] {
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut t);
        [t.tm_year + 1900, t.tm_mon + 1, t.tm_mday, t.tm_hour, t.tm_min, t.tm_sec].map(|v| v as u32)
    }
}

/// Nom de la distribution.
pub fn name() -> String {
    let release = fs::read_to_string("/etc/os-release").unwrap_or_default();
    release.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map_or("Linux".into(), |n| n.replace('"', ""))
}

pub fn self_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| "/proc/self/exe".into())
}

pub fn arguments() -> Vec<String> {
    std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect()
}
/// Le terminal est déjà là.
pub fn attach_console() {}

pub fn being_debugged() -> bool {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    status.lines().find_map(|l| l.strip_prefix("TracerPid:")).is_some_and(|p| p.trim() != "0")
}

/// http et https seulement.
pub fn open_url(url: &str) {
    if url.starts_with("http://") || url.starts_with("https://") {
        let mut c = Command::new("xdg-open");
        let _ = spawn_detached(session::as_user(c.arg(url).stdout(Stdio::null()).stderr(Stdio::null())));
    }
}

/// Relance ce programme avec pkexec, et donne son code de sortie. `None` : refusé, ou impossible.
pub fn relaunch_as_admin(arguments: &[String]) -> Option<i32> {
    // pkexec vide l'environnement : on repasse de quoi ouvrir la fenêtre.
    let mut c = Command::new("pkexec");
    c.arg("env");
    for n in ["DISPLAY", "XAUTHORITY", "XDG_CURRENT_DESKTOP", "WAYLAND_DISPLAY", "RUSTINE_SCALE"] {
        if let Some(v) = std::env::var_os(n) {
            let mut a = std::ffi::OsString::from(format!("{n}="));
            a.push(v);
            c.arg(a);
        }
    }
    let code = c.arg(self_path()).args(arguments).status().ok()?.code()?;
    (code != 126 && code != 127).then_some(code)
}

pub fn message_box(message: &str) {
    eprintln!("{message}");
    if ["DISPLAY", "WAYLAND_DISPLAY"].iter().all(|v| std::env::var_os(v).is_none()) {
        return;
    }
    let zenity = format!("--text={message}");
    let programs: [&[&str]; 3] = [
        &["kdialog", "--title", "Rustine", "--msgbox", message],
        &["zenity", "--info", "--no-markup", "--title=Rustine", &zenity],
        &["xmessage", message],
    ];
    for p in programs {
        if session::as_user(Command::new(p[0]).args(&p[1..])).status().is_ok() {
            return;
        }
    }
}
