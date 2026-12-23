//! Descriptions des modules, et contrôle d'un projet avant la fabrication.

use rustine_core::binary::Pattern;
use rustine_core::model::*;
use rustine_core::regfile::parse_reg;
use std::collections::HashSet;

/// Le chemin d'export, lisible : « <dossier de game.exe>/mods/a.pak ».
pub fn destination_text(path: &str, to: Destination, base: &str, known: KnownFolder) -> String {
    let folder = match to {
        Destination::Path => return path.into(),
        Destination::Patcher => format!("<{}>", tr!("folder of the patcher")),
        Destination::Target => format!("<{}>", tr!("folder of %1", base)),
        Destination::Known => format!("<{}>", tr!(KNOWN_FOLDER_NAMES[known as usize])),
        Destination::Variable => format!("%{base}%"),
        Destination::Ask => format!("<{}>", tr!("folder chosen by the user")),
    };
    format!("{folder}/{path}")
}

/// Fichiers visés par les modules, sans doublon.
pub fn targets(modules: &[Module]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for m in modules {
        let t = match m {
            Module::OffsetPatch(m) => &m.target,
            Module::SnrPatch(m) => &m.target,
            Module::TextPatch(m) => &m.target,
            Module::FileCheck(m) => &m.target,
            Module::Loader(m) => &m.target,
            _ => continue,
        };
        if !t.is_empty() && !out.contains(t) {
            out.push(t.clone())
        }
    }
    out
}
/// Variables qui peuvent contenir un dossier, sans les %.
pub fn folders(modules: &[Module]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let names = modules.iter().flat_map(|m| match m {
        Module::SetFolder(m) => vec![&m.variable],
        Module::RegistryPaths(m) => m.entries.iter().map(|e| &e.variable).collect(),
        _ => vec![],
    });
    for n in names {
        if !n.is_empty() && !same_name(&out, n) {
            out.push(n.clone())
        }
    }
    out
}
fn same_name(all: &[String], name: &str) -> bool {
    all.iter().any(|n| n.to_lowercase() == name.to_lowercase())
}

/// Ce que fait un module, en une ligne.
pub fn description(p: &Project, index: usize) -> String {
    let count = |target: &str, n: usize| format!("{target}  ({n})");
    let s = match &p.modules[index] {
        Module::RegistryPaths(m) => m.entries.iter().map(|e| &*e.variable).collect::<Vec<_>>().join(", "),
        Module::RegistryCheck(m) => m.key.clone(),
        Module::RegistryPatch(m) => m.text.lines().find(|l| l.starts_with('[')).unwrap_or_default().into(),
        Module::OffsetPatch(m) => count(&m.target, m.entries.len()),
        Module::SnrPatch(m) => count(&m.target, m.entries.len()),
        Module::TextPatch(m) => count(&m.target, m.entries.len()),
        Module::Loader(m) => count(&m.target, m.entries.len()),
        Module::FileCheck(m) => m.target.clone(),
        Module::AttachedFile(m) => tr!("%1  (%2 bytes)", destination_text(&m.path, m.to, &m.base, m.known), m.data.len()),
        Module::AttachedFolder(m) => {
            let bytes: usize = m.files.iter().map(|f| f.data.len()).sum();
            let size = tr!("%1 files, %2 bytes", m.files.len(), bytes);
            format!("{}  ({size})", destination_text(&m.path, m.to, &m.base, m.known))
        }
        Module::Event(e) => {
            let when = match e.when {
                EventWhen::Fails => tr!("fails"),
                EventWhen::Succeeds => tr!("succeeds"),
                EventWhen::Any => tr!("ends (any result)"),
            };
            let to = event_destination(e, index, p.modules.len());
            let then = match p.modules.get(to) {
                _ if e.stop => tr!("stop patching").into(),
                None => tr!("go to the end").into(),
                Some(m) => tr!("go to #%1 %2", to + 1, tr!(m.title())),
            };
            tr!("if last module %1: ", when) + &then
        }
        Module::DeleteFile(m) => m.target.clone(),
        Module::MoveFile(m) => format!("{} -> {}", m.source, m.destination),
        Module::FileTime(m) if m.write => format!("{} -> {}", m.variable, m.target),
        Module::FileTime(m) => format!("{} -> {}", m.target, m.variable),
        Module::FindNextFile(m) => {
            let slash = if m.folder.is_empty() { "" } else { "/" };
            format!("{}{slash}{} -> %{}%", m.folder, m.name, m.variable)
        }
        Module::LogMessage(m) => m.text.clone(),
        Module::WindowsCheck(m) => {
            let sign = match m.version {
                VersionMatch::Exactly => "=",
                VersionMatch::AtLeast => ">=",
                VersionMatch::AtMost => "<=",
            };
            match WINDOWS_VERSIONS.iter().find(|v| v.1 == m.build) {
                Some((name, _)) => format!("{sign} {name}"),
                None => format!("{sign} build {}", m.build),
            }
        }
        Module::SetFolder(m) if m.contains.is_empty() => format!("%{}%", m.variable),
        Module::SetFolder(m) => format!("<{}> -> %{}%", tr!("folder of %1", m.contains), m.variable),
    };
    first_lines(&s)
}

/// Un texte court, sur une ligne.
pub fn first_lines(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect()
}

/// Problèmes à corriger (bloquants) et remarques.
#[derive(Debug, Default)]
pub struct Review {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

fn usable(search: &str) -> bool {
    Pattern::parse(search).is_some_and(|p| p.fixed() > 0)
}
fn has_wildcard(s: &str) -> bool {
    s.contains(['*', '?'])
}
/// Nom de fichier que Windows refuserait.
fn refused(path: &str) -> bool {
    path.contains(['<', '>', ':', '"', '|', '?', '*', '\\']) || path.split('/').any(|part| part.ends_with(['.', ' ']))
}

pub fn review(p: &Project, linux: bool, windows: bool) -> Review {
    let mut r = Review::default();
    if p.modules.is_empty() {
        r.errors.push(tr!("Please insert something to patch!").into())
    }
    if !linux && !windows {
        r.errors.push(tr!("No platform selected (see Output).").into())
    }
    let (mut registry, mut windows_only) = (false, false);
    let jumps = flow(&p.modules);
    for (i, m) in p.modules.iter().enumerate() {
        let name = format!("#{} {}: ", i + 1, tr!(m.title()));
        let Review { errors, warnings } = &mut r;
        let mut error = |s: &str| errors.push(format!("{name}{s}"));
        let mut warning = |s: String| warnings.push(format!("{name}{s}"));
        let no_target = tr!("no target file specified");
        let mut destination = |to, base: &str| match to {
            Destination::Target if base.is_empty() => Some(no_target),
            Destination::Target => {
                if !targets(&p.modules).iter().any(|t| t == base) {
                    warning(tr!("no module uses the target %1", base))
                }
                None
            }
            Destination::Variable if base.is_empty() => Some(tr!("no variable name")),
            Destination::Variable => {
                // Le dossier doit être trouvé plus haut dans le script.
                if !same_name(&folders(&p.modules[..i]), base) {
                    warning(tr!("no module before it sets %%1%", base))
                }
                None
            }
            _ => None,
        };
        match m {
            Module::OffsetPatch(m) => {
                if m.target.is_empty() {
                    error(no_target)
                }
                if m.entries.is_empty() && m.new_size == 0 {
                    error(tr!("no patch data"))
                }
            }
            Module::SnrPatch(m) => {
                if m.target.is_empty() {
                    error(no_target)
                }
                if m.entries.is_empty() {
                    error(tr!("no patch data"))
                }
                for _ in m.entries.iter().filter(|e| !usable(&e.search) || Pattern::parse(&e.replace).is_none()) {
                    error(tr!("invalid pattern"))
                }
            }
            Module::TextPatch(m) => {
                if m.target.is_empty() {
                    error(no_target)
                }
                if m.entries.is_empty() {
                    error(tr!("no patch data"))
                }
            }
            Module::FileCheck(m) => {
                if m.target.is_empty() {
                    error(no_target)
                }
                if m.check_pattern && Pattern::parse(&m.pattern).is_none() {
                    error(tr!("invalid pattern"))
                }
            }
            Module::AttachedFile(m) => {
                let asked = m.select_path && m.to == Destination::Path;
                if m.path.is_empty() && !asked || m.path.ends_with(['/', '\\']) {
                    error(tr!("no file name"))
                }
                if let Some(e) = destination(m.to, &m.base) {
                    error(e)
                }
            }
            Module::AttachedFolder(m) => {
                if m.files.is_empty() && m.empty_folders.is_empty() {
                    error(tr!("no file"))
                }
                if let Some(e) = destination(m.to, &m.base) {
                    error(e)
                }
                let mut seen = HashSet::new();
                for f in m.files.iter().filter(|_| windows) {
                    if !seen.insert(f.path.to_lowercase()) {
                        warning(tr!("on Windows, this name is already used by another file: %1", f.path))
                    } else if refused(&f.path) {
                        warning(tr!("Windows does not accept this file name: %1", f.path))
                    }
                }
            }
            Module::SetFolder(m) => {
                if m.variable.is_empty() {
                    error(tr!("no variable name"))
                }
                if m.entries.is_empty() && !m.ask {
                    error(tr!("no folder to try"))
                }
                if has_wildcard(&m.contains) {
                    error(tr!("wildcards are not allowed here"))
                }
            }
            Module::RegistryPatch(m) => {
                registry = true;
                if let Err(e) = parse_reg(&m.text, &mut |s| Some(s.into())) {
                    // Un dword peut venir d'une question ou d'une variable : connu seulement à l'exécution.
                    if m.text.contains(['$', '%']) { warning(format!("{e}{}", tr!(" (before variables are replaced)"))) } else { error(&e) }
                }
            }
            Module::RegistryPaths(_) | Module::RegistryCheck(_) => registry = true,
            Module::DeleteFile(m) => {
                if m.target.is_empty() {
                    error(no_target)
                }
                if has_wildcard(&m.target) {
                    error(tr!("wildcards are not allowed here, use [Find Next File]"))
                }
            }
            Module::MoveFile(m) => {
                if m.source.is_empty() {
                    error(no_target)
                }
                if m.destination.is_empty() {
                    error(tr!("no destination"))
                }
                if has_wildcard(&m.source) || has_wildcard(&m.destination) {
                    error(tr!("wildcards are not allowed here, use [Find Next File]"))
                }
            }
            Module::FileTime(m) => {
                if m.target.is_empty() {
                    error(no_target)
                }
                if m.variable.is_empty() {
                    error(tr!("no variable name"))
                }
            }
            Module::FindNextFile(m) => {
                if m.variable.is_empty() {
                    error(tr!("no variable name"))
                }
            }
            Module::Loader(m) => {
                if m.target.is_empty() {
                    error(no_target)
                }
                if m.entries.is_empty() {
                    error(tr!("no patch data"))
                }
                let valid = |e: &LoaderEntry| {
                    let expected = e.search.is_empty() || Pattern::parse(&e.search).is_some();
                    Pattern::parse(&e.replace).is_some() && (usable(&e.search) || e.use_address && expected)
                };
                for _ in m.entries.iter().filter(|e| !valid(e)) {
                    error(tr!("invalid pattern"))
                }
            }
            Module::WindowsCheck(_) => windows_only = true,
            Module::Event(_) => {
                if jumps.endless.contains(&i) {
                    error(tr!("this jump starts a loop that never ends"))
                }
                if jumps.blind.contains(&i) {
                    warning(tr!("no module gives a result before it").into())
                }
            }
            Module::LogMessage(_) => {}
        }
    }
    if registry && linux {
        r.warnings.push(tr!("Registry modules always fail on Linux: there is no registry.").into())
    }
    if windows_only && linux {
        r.warnings.push(tr!("[Check Windows Version] always fails on Linux.").into())
    }
    r
}
