//! Met les modèles de patchs, fabriqués par build.sh dans `stubs/`, à l'intérieur du studio.

use std::path::{Path, PathBuf};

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
}
