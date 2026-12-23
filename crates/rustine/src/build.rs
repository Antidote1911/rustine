//! Fabrication d'un patch : un modèle, son icône, puis le projet collé à la fin.

use crate::icon;
use rustine_core::model::Project;
use rustine_core::payload::build_executable;
use rustine_core::protect::{Signer, encrypt};
use rustine_core::text::split_quoted;
use rustine_core::{Bytes, paths};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Linux,
    Windows,
}

#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Commande qui compresse le modèle, « %s » étant le fichier ; vide : aucune.
    pub packer: String,
    pub protect: bool,
}

const LINUX: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/stub-linux"));
const WINDOWS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/stub-windows.exe"));

fn stub_name(p: Platform) -> &'static str {
    match p {
        Platform::Linux => "stub-linux",
        Platform::Windows => "stub-windows.exe",
    }
}
/// Le modèle intégré, ou celui du dossier RUSTINE_STUBS.
pub fn stub(p: Platform) -> Option<Cow<'static, [u8]>> {
    if let Some(dir) = std::env::var_os("RUSTINE_STUBS") {
        return fs::read(Path::new(&dir).join(stub_name(p))).ok().map(Cow::Owned);
    }
    Some(if p == Platform::Linux { LINUX } else { WINDOWS }).filter(|s| !s.is_empty()).map(Cow::Borrowed)
}

fn pack(stub: Bytes, platform: Platform, packer: &str) -> Result<Bytes, String> {
    let mut words = split_quoted(packer);
    if words.is_empty() || !packer.contains("%s") {
        return Err(tr!("Packer: '%s' (the file to pack) is missing in the command line.").into());
    }
    let no_folder = |_| tr!("Can't write to the temporary folder.").to_string();
    let dir = tempfile::tempdir().map_err(no_folder)?;
    let copy = dir.path().join(stub_name(platform));
    fs::write(&copy, stub).and_then(|()| make_executable(&copy)).map_err(no_folder)?;
    words.iter_mut().for_each(|w| *w = w.replace("%s", &paths::text(&copy)));

    let failed = |why: &str| format!("{}{why}", tr!("Packer failed:\n"));
    let (mut out, end) = io::pipe().map_err(|e| failed(&e.to_string()))?;
    let errors = end.try_clone().map_err(|e| failed(&e.to_string()))?;
    let mut run = Command::new(&words[0]);
    let mut child = run.args(&words[1..]).stdin(Stdio::null()).stdout(end).stderr(errors).spawn().map_err(|e| failed(&e.to_string()))?;
    drop(run); // sinon la lecture n'aurait pas de fin
    let reader = std::thread::spawn(move || {
        let mut text = vec![];
        let _ = out.read_to_end(&mut text);
        String::from_utf8_lossy(&text).into_owned()
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(None) if start.elapsed() > Duration::from_secs(300) => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Ok(s) => break s,
            Err(_) => break None,
        }
    };
    if !status.is_some_and(|s| s.success()) {
        let text = reader.join().unwrap_or_default();
        let skipped = text.chars().count().saturating_sub(1500);
        return Err(failed(&text.chars().skip(skipped).collect::<String>()));
    }
    fs::read(&copy).map_err(|_| format!("{}{}", tr!("Can't read "), copy.display()))
}

#[cfg(unix)]
fn make_executable(p: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(p)?.permissions().mode();
    fs::set_permissions(p, fs::Permissions::from_mode(mode | 0o111))
}
#[cfg(not(unix))]
fn make_executable(_: &Path) -> io::Result<()> {
    Ok(())
}

/// Écrit tout ou rien : en cas d'échec, l'ancien fichier reste intact.
pub fn write_whole(p: &Path, data: &[u8], executable: bool) -> io::Result<()> {
    let whole = std::path::absolute(p)?;
    // Un lien reste un lien.
    let place = whole.canonicalize().unwrap_or(whole);
    let mut f = tempfile::Builder::new().prefix(".rustine-").tempfile_in(paths::parent(&place))?;
    f.write_all(data)?;
    f.as_file().sync_all()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Ceux de l'ancien fichier, sinon ceux qu'aurait un fichier ordinaire.
        let mode = match fs::metadata(&place) {
            Ok(m) => m.permissions().mode(),
            Err(_) => {
                let probe = tempfile::Builder::new().permissions(fs::Permissions::from_mode(0o666)).tempfile_in(paths::parent(&place))?;
                probe.as_file().metadata()?.permissions().mode()
            }
        };
        fs::set_permissions(f.path(), fs::Permissions::from_mode(if executable { mode | 0o111 } else { mode }))?;
    }
    let _ = executable;
    f.persist(place).map_err(|e| e.error)?;
    Ok(())
}

/// Le patch, prêt à écrire.
pub fn make(p: &Project, platform: Platform, options: &Options) -> Result<Bytes, String> {
    let mut stub = stub(platform).ok_or(tr!("Patch template not found. Rebuild the project."))?.into_owned();
    let mut project = p.clone();
    let signer = if options.protect {
        let text = tr!("Can't prepare the signing key. Check the patch template and system random source.");
        Some(Signer::prepare(&mut stub).ok_or(text)?)
    } else {
        None
    };
    if !p.info.icon.is_empty() {
        project.info.icon = match platform {
            Platform::Linux => icon::pixels48(&p.info.icon),
            Platform::Windows => {
                stub = icon::set_exe_icon(stub, &p.info.icon).ok_or(tr!("Can't change the icon of the patcher."))?;
                vec![]
            }
        }
    }
    // Le modèle est compressé avant l'ajout des données.
    if !options.packer.is_empty() {
        stub = pack(stub, platform, &options.packer)?
    }
    Ok(match signer {
        None => build_executable(&stub, project, None),
        Some(s) => {
            let key = s.public();
            let mut exe = build_executable(&stub, project, Some(&|d| encrypt(&key, d)));
            s.sign(&mut exe);
            exe
        }
    })
}

/// Fabrique et écrit un patch ; donne son empreinte SHA-256.
pub fn create(p: &Project, platform: Platform, output: &Path, options: &Options) -> Result<String, String> {
    let exe = make(p, platform, options)?;
    write_whole(output, &exe, platform == Platform::Linux).map_err(|e| format!("{}{e}", tr!("Can not write patcher to disk!\n")))?;
    Ok(Sha256::digest(&exe).iter().map(|b| format!("{b:02x}")).collect())
}
