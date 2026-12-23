//! Chemins : les règles de `std::filesystem` dont le format des notes et la restauration dépendent.

use std::ffi::OsStr;
use std::path::{Component, MAIN_SEPARATOR_STR, Path, PathBuf};

pub fn text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}
pub fn file_name(p: &Path) -> String {
    if ends_with_separator(p) { String::new() } else { p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }
}
pub fn parent(p: &Path) -> PathBuf {
    p.parent().unwrap_or(p).to_path_buf()
}
/// `p` avec `suffix` collé à son nom.
pub fn appended(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    s.into()
}
pub fn ends_with_separator(p: &Path) -> bool {
    let is = |b: &u8| *b == b'/' || (cfg!(windows) && *b == b'\\');
    p.as_os_str().as_encoded_bytes().last().is_some_and(is)
}
/// Autre chose que la racine.
pub fn has_relative_part(p: &Path) -> bool {
    p.components().any(|c| !matches!(c, Component::Prefix(_) | Component::RootDir))
}
/// Sans la racine : toujours à partir d'un dossier.
pub fn relative_part(p: &Path) -> PathBuf {
    let mut o: PathBuf = p.components().filter(|c| !matches!(c, Component::Prefix(_) | Component::RootDir)).collect();
    if ends_with_separator(p) && !o.as_os_str().is_empty() {
        o.push("")
    }
    o
}

/// Sans « . » ni « .. », et sans toucher au disque. Un « / » final est gardé.
pub fn normal(p: &Path) -> PathBuf {
    let mut o = PathBuf::new();
    let mut folder = ends_with_separator(p);
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => match o.components().next_back() {
                Some(Component::Normal(_)) => {
                    o.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => o.push(".."),
            },
            c => o.push(c),
        }
    }
    folder |= matches!(p.as_os_str().as_encoded_bytes(), [.., b'/', b'.']);
    if o.as_os_str().is_empty() {
        o.push(".")
    } else if folder && has_relative_part(&o) {
        o.push("")
    }
    o
}

/// Windows : sans le préfixe `\\?\` que les autres programmes comprennent mal.
fn plain(p: PathBuf) -> PathBuf {
    if cfg!(windows) {
        let s = p.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{rest}").into();
        }
        if let Some(rest) = s.strip_prefix(r"\\?\").filter(|r| r.as_bytes().get(1) == Some(&b':')) {
            return rest.into();
        }
    }
    p
}

pub fn canonical(p: &Path) -> std::io::Result<PathBuf> {
    p.canonicalize().map(plain)
}

/// Liens suivis pour la partie qui existe ; le reste est ajouté tel quel.
pub fn canonical_or(p: &Path) -> PathBuf {
    let whole = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    // « .. » se suit après les liens : seul un chemin inexistant est réduit sans le disque.
    let parts: Vec<Component> = p.components().collect();
    for n in (1..=parts.len()).rev() {
        let head: PathBuf = parts[..n].iter().collect();
        if let Ok(real) = canonical(&head) {
            let mut o = real;
            o.extend(&parts[n..]);
            let o = normal(&o);
            return o.components().collect();
        }
    }
    normal(&whole).components().collect()
}
/// Dossier canonique, mais pas le fichier : un lien reste un lien.
pub fn place_of(p: &Path) -> PathBuf {
    canonical_or(&parent(p)).join(p.file_name().unwrap_or(OsStr::new("")))
}

/// Chemin relatif lu dans une note ou un projet : ne doit pas sortir de son dossier.
pub fn inside(s: &str) -> bool {
    !s.is_empty() && Path::new(s).components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// Avec des « / » ; « . » si c'est le même dossier.
pub fn relative_to(p: &Path, dir: &Path) -> String {
    let (a, b): (Vec<_>, Vec<_>) = (p.components().collect(), dir.components().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let up = std::iter::repeat_n("..".to_string(), b.len() - same);
    let parts: Vec<String> = up.chain(a[same..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned())).collect();
    if parts.is_empty() { ".".into() } else { parts.join("/") }
}

/// « nom.txt », « nom (1).txt », « nom (2).txt »...
pub fn numbered(p: &Path, n: usize) -> PathBuf {
    if n == 0 {
        return p.to_path_buf();
    }
    let part = |s: Option<&OsStr>| s.map(|s| s.to_string_lossy().into_owned());
    let extension = part(p.extension()).map_or(String::new(), |e| format!(".{e}"));
    p.with_file_name(format!("{} ({n}){extension}", part(p.file_stem()).unwrap_or_default()))
}

/// Sous Linux, « \ » sépare aussi les dossiers d'un chemin écrit pour Windows.
pub fn native(s: &str) -> String {
    if cfg!(windows) { s.into() } else { s.replace('\\', MAIN_SEPARATOR_STR) }
}

pub fn is_dir_itself(p: &Path) -> bool {
    p.symlink_metadata().is_ok_and(|m| m.is_dir())
}
/// Existe, même si c'est un lien brisé.
pub fn present(p: &Path) -> bool {
    p.symlink_metadata().is_ok()
}
