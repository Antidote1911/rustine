//! La ligne de commande.

use crate::build::{Options, Platform, create};
use crate::document::read_project;
use crate::review::review;
use std::path::PathBuf;

const HELP: &str = "Rustine - an old-school patcher

Usage: rustine [project.rustine]
       rustine [--build-linux <file>] [--build-windows <file>] [--packer <command>] [--protect] <project.rustine>

  --build-linux <file>    create the Linux patcher and quit
  --build-windows <file>  create the Windows patcher and quit
  --packer <command>      compress the patcher template first, e.g. \"upx -q %s\"
  --protect               sign each patcher with Ed25519 and print its SHA-256 checksum
  -h, --help              show this help
  -v, --version           show the version";

#[derive(Default)]
struct Arguments {
    outputs: Vec<(Platform, PathBuf)>,
    options: Options,
    project: Option<PathBuf>,
}

/// `Err` : texte à afficher avant de quitter, et si c'est une erreur.
fn arguments() -> Result<Arguments, (String, bool)> {
    let mut a = Arguments::default();
    let mut all = std::env::args_os().skip(1);
    let wrong = |s: String| (format!("{s}\n\n{HELP}"), true);
    while let Some(w) = all.next() {
        let text = w.to_string_lossy().into_owned();
        let (name, attached) = match text.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n.to_string(), Some(v.into())),
            _ => (text, None),
        };
        let mut value = || attached.clone().or_else(|| all.next()).ok_or_else(|| wrong(format!("Missing value after '{name}'.")));
        match &*name {
            "--build-linux" => a.outputs.push((Platform::Linux, value()?.into())),
            "--build-windows" => a.outputs.push((Platform::Windows, value()?.into())),
            "--packer" => a.options.packer = value()?.to_string_lossy().into_owned(),
            "--protect" => a.options.protect = true,
            "-h" | "--help" => return Err((HELP.into(), false)),
            "-v" | "--version" => return Err((format!("rustine {}", env!("CARGO_PKG_VERSION")), false)),
            _ if name.starts_with('-') && name.len() > 1 => return Err(wrong(format!("Unknown option '{name}'."))),
            _ => a.project = Some(w.into()),
        }
    }
    a.outputs.sort_by_key(|o| o.0 == Platform::Windows);
    if a.options.protect && a.outputs.is_empty() {
        return Err(wrong("'--protect' needs an output.".into()));
    }
    Ok(a)
}

/// Comme sha256sum : un nom inhabituel est échappé, et la ligne commence alors par « \ ».
fn checksum_line(sha256: &str, name: &str) -> String {
    let escaped = name.replace('\\', "\\\\").replace('\r', "\\r").replace('\n', "\\n");
    format!("{}{sha256}  {escaped}", if escaped == name { "" } else { "\\" })
}

/// Fabrication sans fenêtre.
fn build(a: Arguments) -> Result<(), String> {
    let path = a.project.ok_or("no project")?;
    let project = read_project(&path)?;
    let on = |p| a.outputs.iter().any(|o| o.0 == p);
    let r = review(&project, on(Platform::Linux), on(Platform::Windows));
    r.warnings.iter().for_each(|w| eprintln!("{w}"));
    if !r.errors.is_empty() {
        return Err(r.errors.join("\n"));
    }
    for (platform, output) in &a.outputs {
        let sha256 = create(&project, *platform, output, &a.options)?;
        if a.options.protect {
            println!("{}", checksum_line(&sha256, &output.to_string_lossy()))
        }
    }
    Ok(())
}

/// Ce que demande la ligne de commande : ouvrir la fenêtre, ou quitter avec ce code.
pub enum Start {
    Window,
    Quit(i32),
}

pub fn start() -> Start {
    // Programme sans console : les textes vont dans celle d'où il est lancé.
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
    let a = match arguments() {
        Ok(a) => a,
        Err((text, false)) => {
            println!("{text}");
            return Start::Quit(0);
        }
        Err((text, true)) => {
            eprintln!("{text}");
            return Start::Quit(2);
        }
    };
    if a.outputs.is_empty() {
        return Start::Window;
    }
    match build(a) {
        Ok(()) => Start::Quit(0),
        Err(e) => {
            eprintln!("{e}");
            Start::Quit(1)
        }
    }
}
