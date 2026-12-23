mod chooser;
mod process;

pub use chooser::Chooser;
pub use process::launch;
use rustine_core::host::{FileTimes, SystemVersion};
use rustine_core::model::{FileAttributes, KnownFolder};
use rustine_core::regfile::{RegKind, RegOp, RegValue};
use rustine_core::{msg, paths};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Console::*;
use windows_sys::Win32::System::Diagnostics::Debug::*;
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::FSCTL_SET_COMPRESSION;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::GUID;

/// UTF-16, terminé par un zéro.
pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
/// Texte UTF-16 terminé par un zéro.
///
/// # Safety
/// `p` est nul, ou un texte valable.
unsafe fn text_at(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let size = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, size) })
}

pub fn message_of(code: u32) -> String {
    let mut p: *mut u16 = null_mut();
    let flags = FORMAT_MESSAGE_ALLOCATE_BUFFER | FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS;
    unsafe {
        let n = FormatMessageW(flags, null(), code, 0, (&raw mut p).cast(), 0, null());
        if n == 0 {
            return format!("error {code}");
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n as usize));
        LocalFree(p.cast());
        s.trim_end_matches(['\n', '\r', '.']).into()
    }
}
fn last_error<T>() -> Result<T, String> {
    Err(message_of(unsafe { GetLastError() }))
}
fn check(ok: i32) -> Result<(), String> {
    if ok != 0 { Ok(()) } else { last_error() }
}

/// Fermé à la fin.
pub(crate) struct Handle(pub HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe { CloseHandle(self.0) };
        }
    }
}
fn open(p: &Path, access: u32, share: u32, flags: u32) -> Result<Handle, u32> {
    let h = unsafe { CreateFileW(wide(p).as_ptr(), access, share, null(), OPEN_EXISTING, flags, null_mut()) };
    if h == INVALID_HANDLE_VALUE { Err(unsafe { GetLastError() }) } else { Ok(Handle(h)) }
}
const SHARED: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;

/// Une ligne de commande que CommandLineToArgvW relira à l'identique.
pub fn quote_arguments(arguments: &[String]) -> String {
    let quoted = arguments.iter().map(|a| {
        let (mut o, mut slashes) = (String::from('"'), 0);
        for c in a.chars() {
            if c == '\\' {
                slashes += 1;
                continue;
            }
            o.extend(std::iter::repeat_n('\\', if c == '"' { slashes * 2 + 1 } else { slashes }));
            slashes = 0;
            o.push(c)
        }
        o.extend(std::iter::repeat_n('\\', slashes * 2));
        o + "\""
    });
    quoted.collect::<Vec<_>>().join(" ")
}

pub fn env(name: &str) -> Option<String> {
    if name.is_empty() || name.contains(['=', '\0']) {
        return None;
    }
    std::env::var_os(name).map(|v| v.to_string_lossy().into_owned())
}

fn shell_folder(id: &GUID) -> Option<PathBuf> {
    let mut p = null_mut();
    unsafe {
        let ok = SHGetKnownFolderPath(id, 0, null_mut(), &mut p) >= 0;
        let s = text_at(p);
        CoTaskMemFree(p.cast());
        ok.then(|| s.into())
    }
}
pub fn known_folder(folder: KnownFolder) -> Option<PathBuf> {
    let id = match folder {
        KnownFolder::Temp => return Some(std::env::temp_dir()),
        KnownFolder::Home => FOLDERID_Profile,
        KnownFolder::Config => FOLDERID_RoamingAppData,
        KnownFolder::Data => FOLDERID_LocalAppData,
        KnownFolder::Documents => FOLDERID_Documents,
        KnownFolder::Desktop => FOLDERID_Desktop,
        KnownFolder::Downloads => FOLDERID_Downloads,
        KnownFolder::Programs => FOLDERID_ProgramFiles,
        #[allow(unreachable_patterns)]
        _ => return None,
    };
    shell_folder(&id)
}

// ---------------------------------------------------------------- registre

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { RegCloseKey(self.0) };
        }
    }
}
/// « HKEY_LOCAL_MACHINE\SOFTWARE\... » : racine et sous-clé.
fn split_key(key: &str) -> Option<(HKEY, &str)> {
    let (root, sub) = key.split_once('\\').unwrap_or((key, ""));
    let root = match root.to_ascii_uppercase().as_str() {
        "HKEY_LOCAL_MACHINE" | "HKLM" => HKEY_LOCAL_MACHINE,
        "HKEY_CURRENT_USER" | "HKCU" => HKEY_CURRENT_USER,
        "HKEY_CLASSES_ROOT" | "HKCR" => HKEY_CLASSES_ROOT,
        "HKEY_USERS" | "HKU" => HKEY_USERS,
        "HKEY_CURRENT_CONFIG" => HKEY_CURRENT_CONFIG,
        _ => return None,
    };
    Some((root, sub.trim_end_matches('\\')))
}
fn view(reg64: bool) -> u32 {
    if reg64 { KEY_WOW64_64KEY } else { KEY_WOW64_32KEY }
}
fn open_key(root: HKEY, sub: &str, access: u32) -> Result<Key, u32> {
    let mut k = Key(null_mut());
    match unsafe { RegOpenKeyExW(root, wide(sub).as_ptr(), 0, access, &mut k.0) } {
        ERROR_SUCCESS => Ok(k),
        e => Err(e),
    }
}
fn read_key(key: &str, reg64: bool) -> Option<Key> {
    let (root, sub) = split_key(key)?;
    open_key(root, sub, KEY_READ | view(reg64)).ok()
}

pub fn reg_key_exists(key: &str, reg64: bool) -> bool {
    read_key(key, reg64).is_some()
}
pub fn reg_read(key: &str, name: &str, reg64: bool) -> Option<RegValue> {
    let (k, name) = (read_key(key, reg64)?, wide(name));
    let (mut kind, mut size) = (0, 0);
    unsafe {
        if RegQueryValueExW(k.0, name.as_ptr(), null(), &mut kind, null_mut(), &mut size) != ERROR_SUCCESS {
            return None;
        }
        let mut data = vec![0; size as usize];
        let read = RegQueryValueExW(k.0, name.as_ptr(), null(), &mut kind, data.as_mut_ptr(), &mut size);
        data.truncate(size as usize);
        (read == ERROR_SUCCESS).then_some(RegValue { kind, data })
    }
}
pub fn reg_apply(op: &RegOp, reg64: bool) -> Result<(), String> {
    let (root, sub) = split_key(&op.key).ok_or_else(|| msg!("unknown root key"))?;
    let name = wide(&op.name);
    let code = |c: u32| if c == ERROR_SUCCESS { Ok(()) } else { Err(c) };
    let gone = |r: Result<(), u32>| if r == Err(ERROR_FILE_NOT_FOUND) { Ok(()) } else { r };
    let result = match op.kind {
        RegKind::DeleteKey if sub.is_empty() => return Err(msg!("a root key can't be deleted")),
        RegKind::DeleteKey => {
            let (parent, leaf) = sub.rsplit_once('\\').unwrap_or(("", sub));
            let k = open_key(root, parent, KEY_ALL_ACCESS | view(reg64));
            gone(k.and_then(|k| code(unsafe { RegDeleteTreeW(k.0, wide(leaf).as_ptr()) })))
        }
        RegKind::DeleteValue => {
            let k = open_key(root, sub, KEY_SET_VALUE | view(reg64));
            gone(k.and_then(|k| code(unsafe { RegDeleteValueW(k.0, name.as_ptr()) })))
        }
        RegKind::CreateKey | RegKind::SetValue => unsafe {
            let mut k = Key(null_mut());
            let access = KEY_SET_VALUE | view(reg64);
            let made = RegCreateKeyExW(root, wide(sub).as_ptr(), 0, null(), 0, access, null(), &mut k.0, null_mut());
            let v = &op.value;
            code(made).and_then(|()| match op.kind {
                RegKind::SetValue => code(RegSetValueExW(k.0, name.as_ptr(), 0, v.kind, v.data.as_ptr(), v.data.len() as u32)),
                _ => Ok(()),
            })
        },
    };
    result.map_err(message_of)
}

// ---------------------------------------------------------------- fichiers

pub fn set_attributes(p: &Path, a: &FileAttributes) -> Result<(), String> {
    if a.compressed {
        let f = open(p, GENERIC_READ | GENERIC_WRITE, 0, 0).map_err(message_of)?;
        let (format, mut n) = (COMPRESSION_FORMAT_DEFAULT, 0);
        check(unsafe { DeviceIoControl(f.0, FSCTL_SET_COMPRESSION, (&raw const format).cast(), 2, null_mut(), 0, &mut n, null_mut()) })?
    }
    let flag = |on, f| if on { f } else { 0 };
    let flags = flag(a.hidden, FILE_ATTRIBUTE_HIDDEN)
        | flag(a.readonly, FILE_ATTRIBUTE_READONLY)
        | flag(a.system, FILE_ATTRIBUTE_SYSTEM)
        | flag(a.archive, FILE_ATTRIBUTE_ARCHIVE);
    if flags == 0 { Ok(()) } else { check(unsafe { SetFileAttributesW(wide(p).as_ptr(), flags) }) }
}

/// Demande le droit d'ajouter un fichier, sans en créer.
pub fn can_write_in(dir: &Path) -> bool {
    !matches!(open(dir, FILE_ADD_FILE, SHARED, FILE_FLAG_BACKUP_SEMANTICS), Err(ERROR_ACCESS_DENIED))
}

pub fn adopt(_: &Path) {}

/// Avec le shell : droits demandés au besoin, documents ouverts par leur programme.
fn shell_execute(verb: *const u16, p: &Path, parameters: &str, dir: Option<PathBuf>, quiet: bool) -> Result<Handle, String> {
    let (file, parameters, dir) = (wide(p), wide(parameters), dir.map(wide));
    let mut s = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | if quiet { SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC } else { 0 },
        lpVerb: verb,
        lpFile: file.as_ptr(),
        lpParameters: parameters.as_ptr(),
        lpDirectory: dir.as_ref().map_or(null(), |d| d.as_ptr()),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    check(unsafe { ShellExecuteExW(&mut s) })?;
    Ok(Handle(s.hProcess))
}
pub fn execute(p: &Path, parameters: &str, wait: bool) -> Result<(), String> {
    let h = shell_execute(null(), p, parameters, Some(paths::parent(p)), true)?;
    if wait && !h.0.is_null() {
        unsafe { WaitForSingleObject(h.0, INFINITE) };
    }
    Ok(())
}

pub fn replace_file(source: &Path, target: &Path, used: bool) -> Result<(), String> {
    let (from, to) = (wide(source), wide(target));
    unsafe {
        let attributes = GetFileAttributesW(to.as_ptr());
        if attributes == INVALID_FILE_ATTRIBUTES {
            return last_error();
        }
        let locked = attributes & FILE_ATTRIBUTE_READONLY != 0;
        if locked {
            SetFileAttributesW(to.as_ptr(), attributes & !FILE_ATTRIBUTE_READONLY);
        }
        // ReplaceFile garde les droits, les attributs et la date de création de la cible.
        let mut result = check(ReplaceFileW(to.as_ptr(), from.as_ptr(), null(), REPLACEFILE_IGNORE_MERGE_ERRORS, null(), null()));
        if result.is_err() && used {
            // Programme lancé : l'ancien fichier est écarté, puis effacé tout de suite ou au redémarrage.
            let free = |p: &Vec<u16>| GetFileAttributesW(p.as_ptr()) == INVALID_FILE_ATTRIBUTES || DeleteFileW(p.as_ptr()) != 0;
            let names = (1..100).map(|i| paths::appended(target, &if i == 1 { ".rustine-old".into() } else { format!(".rustine-old{i}") }));
            if let Some(old) = names.map(wide).find(free)
                && MoveFileExW(to.as_ptr(), old.as_ptr(), 0) != 0
            {
                result = check(MoveFileExW(from.as_ptr(), to.as_ptr(), 0));
                if result.is_err() {
                    MoveFileExW(old.as_ptr(), to.as_ptr(), 0);
                } else if DeleteFileW(old.as_ptr()) == 0 {
                    MoveFileExW(old.as_ptr(), null(), MOVEFILE_DELAY_UNTIL_REBOOT);
                }
            }
        }
        if locked {
            SetFileAttributesW(to.as_ptr(), attributes);
        }
        result
    }
}

pub fn read_times(p: &Path) -> Result<FileTimes, String> {
    let f = open(p, FILE_READ_ATTRIBUTES, SHARED, 0).map_err(message_of)?;
    let mut t = [FILETIME::default(); 3];
    let [c, a, m] = &mut t;
    check(unsafe { GetFileTime(f.0, c, a, m) })?;
    let [created, accessed, modified] = t.map(|t| i64::from(t.dwHighDateTime) << 32 | i64::from(t.dwLowDateTime));
    Ok(FileTimes { created, accessed, modified })
}
/// Possible même sur un fichier ouvert ailleurs.
pub fn write_times(p: &Path, t: &FileTimes, which: [bool; 3]) -> Result<(), String> {
    let f = open(p, FILE_WRITE_ATTRIBUTES, SHARED, 0).map_err(message_of)?;
    let times = [t.created, t.accessed, t.modified].map(|v| FILETIME { dwLowDateTime: v as u32, dwHighDateTime: (v >> 32) as u32 });
    let at = |i: usize| if which[i] { &raw const times[i] } else { null() };
    check(unsafe { SetFileTime(f.0, at(0), at(1), at(2)) })
}

// ---------------------------------------------------------------- système

pub fn windows_version() -> Option<SystemVersion> {
    // GetVersionEx s'arrête à Windows 8 pour les programmes sans manifeste de compatibilité.
    let mut v = OSVERSIONINFOEXW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOEXW>() as u32, ..Default::default() };
    if unsafe { RtlGetVersion((&raw mut v).cast()) } != 0 {
        return None;
    }
    // Sur un PC ARM, ce patch x64 est émulé.
    let (mut process, mut native) = (0, 0);
    let arm64 = unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, &mut native) } != 0 && native == IMAGE_FILE_MACHINE_ARM64;
    // 1 : VER_NT_WORKSTATION
    let server = v.wProductType != 1;
    Some(SystemVersion { major: v.dwMajorVersion, minor: v.dwMinorVersion, build: v.dwBuildNumber, server, arm64 })
}
pub fn name() -> String {
    let v = windows_version().unwrap_or_default();
    let (server, arch) = (if v.server { " Server" } else { "" }, if v.arm64 { "arm64" } else { "x64" });
    format!("Windows {}.{}.{}{server} {arch}", v.major, v.minor, v.build)
}
/// Année, mois, jour, heure, minute, seconde.
pub fn local_time() -> [u32; 6] {
    let mut t = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut t) };
    [t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond].map(u32::from)
}

pub fn self_path() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}
pub fn arguments() -> Vec<String> {
    std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect()
}

/// Un programme à fenêtre n'a pas de sortie : celle du terminal qui l'a lancé, s'il y en a un.
pub fn attach_console() {
    unsafe {
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() && AttachConsole(ATTACH_PARENT_PROCESS) != 0 {
            let h = CreateFileW(wide("CONOUT$").as_ptr(), GENERIC_READ | GENERIC_WRITE, SHARED, null(), OPEN_EXISTING, 0, null_mut());
            if h != INVALID_HANDLE_VALUE {
                SetStdHandle(STD_OUTPUT_HANDLE, h);
            }
        }
    }
}

pub fn being_debugged() -> bool {
    let mut remote = 0;
    unsafe { IsDebuggerPresent() != 0 || CheckRemoteDebuggerPresent(GetCurrentProcess(), &mut remote) != 0 && remote != 0 }
}

/// http et https seulement.
pub fn open_url(url: &str) {
    if url.starts_with("http://") || url.starts_with("https://") {
        let _ = shell_execute(wide("open").as_ptr(), Path::new(url), "", None, true);
    }
}

pub fn is_admin() -> bool {
    unsafe {
        let mut t = Handle(null_mut());
        let (mut e, mut n) = (TOKEN_ELEVATION::default(), 0);
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t.0) != 0
            && GetTokenInformation(t.0, TokenElevation, (&raw mut e).cast(), size_of_val(&e) as u32, &mut n) != 0
            && e.TokenIsElevated != 0
    }
}

/// Relance ce programme avec l'accord de l'UAC, et donne son code de sortie. `None` : refusé, ou impossible.
pub fn relaunch_as_admin(arguments: &[String]) -> Option<i32> {
    let verb = wide("runas");
    let h = shell_execute(verb.as_ptr(), &self_path(), &quote_arguments(arguments), None, false).ok().filter(|h| !h.0.is_null())?;
    let mut code = 1;
    unsafe {
        WaitForSingleObject(h.0, INFINITE);
        GetExitCodeProcess(h.0, &mut code);
    }
    Some(code as i32)
}

pub fn message_box(message: &str) {
    unsafe { MessageBoxW(null_mut(), wide(message).as_ptr(), wide("Rustine").as_ptr(), MB_OK | MB_ICONINFORMATION) };
}

/// Nom donné par le système, terminé par un zéro.
fn name_in(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}
