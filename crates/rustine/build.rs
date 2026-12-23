//! Met les modèles de patchs, fabriqués par build.sh dans `stubs/`, à l'intérieur du studio.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let stubs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stubs");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo::rerun-if-changed={}", stubs.display());
    for name in ["stub-linux", "stub-windows.exe"] {
        let from = stubs.join(name);
        println!("cargo::rerun-if-changed={}", from.display());
        let data = std::fs::read(&from).unwrap_or_else(|_| {
            println!("cargo::warning=modèle {name} absent : lancez ./build.sh");
            vec![]
        });
        std::fs::write(out.join(name), data).unwrap()
    }
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        println!("cargo::rerun-if-changed=resources/rustine.rc");
        let icon = out.join("rustine.o");
        let built = ["x86_64-w64-mingw32-windres", "windres"].into_iter().any(|t| {
            let run = Command::new(t).args(["-O", "coff", "-I", "resources", "resources/rustine.rc"]).arg(&icon).status();
            run.is_ok_and(|s| s.success())
        });
        assert!(built, "windres (mingw-w64) est nécessaire pour l'icône du studio Windows");
        println!("cargo::rustc-link-arg-bins={}", icon.display())
    }
}
