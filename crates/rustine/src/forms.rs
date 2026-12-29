//! Contrôle et mise en ordre d'un module saisi dans son formulaire, et outils des formulaires.

use rustine_core::binary::{Image, *};
use rustine_core::field::Field;
use rustine_core::model::*;
use rustine_core::regfile::parse_reg;
use rustine_core::text::{apply_text, matches_regex};
use rustine_core::{Bytes, paths};
use serde_json::Value;
use std::path::{Path, PathBuf};

const FILL_ALL: &str = "Please fill all fields with data!";

pub enum Check<T> {
    Done(T),
    Bad(String),
    /// Demande une confirmation.
    Ask(String, T),
}
fn bad<T>(english: &str) -> Check<T> {
    Check::Bad(tr!(english).into())
}
fn trim(s: &mut String) {
    *s = s.trim().into()
}
/// Nom d'une variable, sans les %.
fn variable(s: &mut String) {
    *s = s.replace('%', "").trim().into()
}
fn complete(to: Destination, base: &str) -> bool {
    !matches!(to, Destination::Target | Destination::Variable) || !base.is_empty()
}

/// Valeurs de départ plus pratiques que celles du modèle.
pub fn prepare(m: &mut Module) {
    match m {
        // Nouveau module : le choix le plus simple. Un ancien chemin reste libre, tel quel.
        Module::AttachedFile(m) if *m == AttachedFile::default() => m.to = Destination::Patcher,
        Module::AttachedFile(m) => m.if_exists = m.rule(),
        Module::FileTime(m) if m.variable.is_empty() => m.variable = "time1".into(),
        Module::WindowsCheck(m) if !WINDOWS_VERSIONS.iter().any(|v| v.1 == m.build) => m.build = WINDOWS_VERSIONS[0].1,
        _ => {}
    }
}

pub fn check_module(m: Module) -> Check<Module> {
    match m {
        Module::OffsetPatch(mut m) => {
            trim(&mut m.target);
            with_target(m.target.is_empty(), m.into())
        }
        Module::SnrPatch(mut m) => {
            trim(&mut m.target);
            with_target(m.target.is_empty(), m.into())
        }
        Module::TextPatch(mut m) => {
            trim(&mut m.target);
            Check::Done(m.into())
        }
        Module::RegistryPatch(m) => match parse_reg(&m.text, &mut |s| Some(s.into())) {
            // Une valeur peut venir d'une question ou d'une variable : connue seulement à l'exécution.
            Err(e) if m.text.contains(['$', '%']) => Check::Ask(e + tr!("\n\nSave anyway?"), m.into()),
            Err(e) => Check::Bad(e),
            Ok(_) => Check::Done(m.into()),
        },
        Module::RegistryCheck(mut m) => {
            trim(&mut m.key);
            if m.key.is_empty() {
                return bad(FILL_ALL);
            }
            match matches_regex("", &m.expected, true) {
                Err(e) if m.query == RegQuery::Regex => Check::Bad(e),
                _ => Check::Done(m.into()),
            }
        }
        Module::FileCheck(mut m) => {
            trim(&mut m.target);
            trim(&mut m.md5);
            if m.target.is_empty() {
                bad("No Filename")
            } else if m.check_md5 && (m.md5.len() != 32 || !m.md5.bytes().all(|b| b.is_ascii_hexdigit())) {
                bad("Invalid MD5 (32 hexadecimal digits).")
            } else if m.check_pattern && Pattern::parse(&m.pattern).is_none() {
                bad("Invalid pattern!")
            } else {
                Check::Done(m.into())
            }
        }
        Module::AttachedFile(mut m) => {
            trim(&mut m.path);
            place(m.to, &mut m.base);
            m.select_path &= m.to == Destination::Path;
            m.overwrite = m.if_exists == IfExists::Overwrite;
            if m.path.is_empty() && !m.select_path {
                bad("Please enter a filename or check 'select exportpath' !")
            } else if m.path.ends_with(['/', '\\']) {
                bad("No Filename")
            } else if !complete(m.to, &m.base) {
                bad(FILL_ALL)
            } else if m.data.is_empty() {
                Check::Ask(tr!("Do you want to save a zero byte file?").into(), m.into())
            } else {
                Check::Done(m.into())
            }
        }
        Module::AttachedFolder(mut m) => {
            trim(&mut m.path);
            place(m.to, &mut m.base);
            if m.files.is_empty() && m.empty_folders.is_empty() {
                bad("Load a folder first.")
            } else if !complete(m.to, &m.base) {
                bad(FILL_ALL)
            } else {
                Check::Done(m.into())
            }
        }
        Module::DeleteFile(mut m) => {
            trim(&mut m.target);
            if m.target.is_empty() { bad("No Filename") } else { Check::Done(m.into()) }
        }
        Module::MoveFile(mut m) => {
            trim(&mut m.source);
            trim(&mut m.destination);
            if m.source.is_empty() || m.destination.is_empty() { bad(FILL_ALL) } else { Check::Done(m.into()) }
        }
        Module::FileTime(mut m) => {
            trim(&mut m.target);
            trim(&mut m.variable);
            if m.target.is_empty() || m.variable.is_empty() { bad(FILL_ALL) } else { Check::Done(m.into()) }
        }
        Module::FindNextFile(mut m) => {
            trim(&mut m.folder);
            trim(&mut m.name);
            variable(&mut m.variable);
            if m.name.is_empty() || m.variable.is_empty() { bad(FILL_ALL) } else { Check::Done(m.into()) }
        }
        Module::Loader(mut m) => {
            trim(&mut m.target);
            if m.target.is_empty() { bad("No Filename") } else { Check::Done(m.into()) }
        }
        Module::SetFolder(mut m) => {
            variable(&mut m.variable);
            trim(&mut m.contains);
            if m.variable.is_empty() {
                bad(FILL_ALL)
            } else if m.entries.is_empty() && !m.ask {
                bad("Add a folder to try, or let the user select it.")
            } else {
                Check::Done(m.into())
            }
        }
        m => Check::Done(m),
    }
}
/// La base ne sert qu'à deux destinations.
fn place(to: Destination, base: &mut String) {
    match to {
        Destination::Target => trim(base),
        Destination::Variable => variable(base),
        _ => base.clear(),
    }
}
/// Sans cible, demande confirmation.
fn with_target(missing: bool, m: Module) -> Check<Module> {
    if missing { Check::Ask(tr!("You have not entered a target filename!\nKeep the module like this?").into(), m) } else { Check::Done(m) }
}

fn read<T: Field + Default>(v: &Value) -> T {
    let mut t = T::default();
    t.set_json(v);
    t
}
/// Une ligne d'un tableau, mise en ordre. `kind` : la clé du module.
pub fn check_entry(kind: &str, v: &Value) -> Result<Value, String> {
    let no = |english: &str| Err(tr!(english).to_string());
    Ok(match kind {
        "textPatch" => {
            let mut e: TextEntry = read(v);
            e.single_wildcard &= !e.regex;
            e.multi_wildcard &= !e.regex;
            apply_text(&mut String::new(), &e)?;
            e.to_json()
        }
        "registryPaths" => {
            let mut e: RegistryPathEntry = read(v);
            variable(&mut e.variable);
            trim(&mut e.key);
            if e.variable.is_empty() || e.key.is_empty() {
                return no(FILL_ALL);
            }
            e.to_json()
        }
        "searchReplace" => {
            let mut e: SnrEntry = read(v);
            let Some(mut s) = Pattern::parse(&e.search) else { return no("Invalid Search Pattern") };
            let Some(mut r) = Pattern::parse(&e.replace) else { return no("Invalid Replace Pattern") };
            if s.fixed() == 0 {
                return no("Can't use this search pattern: it only contains wildcards.");
            }
            if r.fixed() == 0 {
                return no("The replace pattern changes nothing: it only contains wildcards.");
            }
            normalize_patterns(&mut s, &mut r);
            (e.search, e.replace) = (s.to_string(), r.to_string());
            e.to_json()
        }
        "loader" => {
            let mut e: LoaderEntry = read(v);
            [&mut e.library, &mut e.search, &mut e.replace].into_iter().for_each(trim);
            match Pattern::parse(&e.search) {
                None if !(e.use_address && e.search.is_empty()) => return no("Invalid Search Pattern"),
                Some(s) if !e.use_address && s.fixed() == 0 => {
                    return no("Can't use this search pattern: it only contains wildcards.");
                }
                _ => {}
            }
            match Pattern::parse(&e.replace) {
                None => return no("Invalid Replace Pattern"),
                Some(r) if r.fixed() == 0 => return no("The replace pattern changes nothing: it only contains wildcards."),
                _ => {}
            }
            if e.use_address {
                e.nth = 0
            }
            e.to_json()
        }
        _ => {
            let mut e: FolderEntry = read(v);
            trim(&mut e.path);
            trim(&mut e.subfolder);
            if e.from != FolderFrom::Registry {
                e.value.clear()
            }
            if e.from == FolderFrom::Known {
                e.path.clear()
            } else if e.path.is_empty() {
                return no(FILL_ALL);
            }
            e.to_json()
        }
    })
}

/// Où se trouvent les dossiers connus, pour l'aperçu. Même ordre que KnownFolder.
pub const KNOWN_PLACES: [(&str, &str); KNOWN_FOLDER_NAMES.len()] = [
    ("%USERPROFILE%", "~"),
    ("%APPDATA%", "~/.config"),
    ("%LOCALAPPDATA%", "~/.local/share"),
    ("%USERPROFILE%\\Documents", "~/Documents"),
    ("%USERPROFILE%\\Desktop", "~/Desktop"),
    ("%USERPROFILE%\\Downloads", "~/Downloads"),
    ("%TEMP%", "/tmp"),
    ("%ProgramFiles%", "/opt"),
];

#[cfg(unix)]
pub fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata().is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}
#[cfg(not(unix))]
pub fn is_executable(p: &Path) -> bool {
    p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"))
}

/// Contenu d'un dossier : fichiers et dossiers vides, triés. Les liens vers des dossiers ne sont pas suivis.
pub fn scan_folder(root: &Path) -> (Vec<PathBuf>, Vec<PathBuf>, u64) {
    let (mut files, mut empty, mut total) = (vec![], vec![], 0);
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let entries: Vec<PathBuf> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
        if entries.is_empty() && dir != root {
            empty.push(dir)
        }
        for p in entries {
            if paths::is_dir_itself(&p) {
                todo.push(p)
            } else if let Ok(m) = p.metadata()
                && m.is_file()
                && paths::file_name(&p) != ".rustine-added"
            {
                total += m.len();
                files.push(p)
            }
        }
    }
    files.sort();
    empty.sort();
    (files, empty, total)
}

/// Différences entre deux versions d'un programme : une modification par suite d'octets voisins.
pub fn loader_differences(a: &Bytes, b: &Bytes, library: &str) -> Result<(Vec<LoaderEntry>, usize), String> {
    let no = |english: &str| Err(tr!(english).to_string());
    if a == b {
        return no("The files are identical.");
    }
    if Image::parse(a).is_none() || Image::parse(b).is_none() {
        return no("Not a PE or ELF file.");
    }
    if a.len() != b.len() {
        return no("The files have different sizes: they can't be compared for a loader.");
    }
    let (diff, skipped) = compare_files(a, b, AddrMode::Rva);
    if diff.len() > 100_000 {
        return no("These files are too different.");
    }
    let one = |run: &[OffsetEntry]| {
        let join = |byte: fn(&OffsetEntry) -> u8| Pattern(run.iter().map(|e| Some(byte(e))).collect()).to_string();
        LoaderEntry {
            library: library.into(),
            use_address: true,
            address: run[0].offset,
            search: join(|e| e.old_byte),
            replace: join(|e| e.new_byte),
            nth: 0,
        }
    };
    Ok((diff.chunk_by(|x, y| y.offset == x.offset + 1).map(one).collect(), skipped))
}

/// Deux motifs sans joker, de même longueur : leurs différences à partir de cet offset.
pub fn hex_differences(old: &str, new: &str, offset: u64) -> Result<Vec<OffsetEntry>, String> {
    let no = |english: &str| Err(tr!(english).to_string());
    let (Some(a), Some(b)) = (Pattern::parse(old), Pattern::parse(new)) else {
        return no("Enter a hexpattern (without wildcards). Example:  AB 12 CD 34 EF");
    };
    if a.len() != b.len() {
        return no("Both patterns must have the same length.");
    }
    if a.fixed() < a.len() || b.fixed() < b.len() {
        return no("Wildcards are not allowed here.");
    }
    let pairs = a.0.iter().flatten().zip(b.0.iter().flatten()).zip(offset..);
    let changed = pairs.filter(|((x, y), _)| x != y);
    Ok(changed.map(|((x, y), offset)| OffsetEntry { offset, old_byte: *x, new_byte: *y }).collect())
}
