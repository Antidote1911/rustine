//! Icône et manifeste du patch Windows, compilés par windres et liés au programme.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo::rerun-if-changed=resources");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("stub.o");
    let tool = ["x86_64-w64-mingw32-windres", "windres"].into_iter().find(|t| {
        let run = Command::new(t).args(["-O", "coff", "-I", "resources", "resources/stub.rc"]).arg(&out).status();
        run.is_ok_and(|s| s.success())
    });
    assert!(tool.is_some(), "windres (mingw-w64) est nécessaire pour l'icône du patch Windows");
    println!("cargo::rustc-link-arg-bins={}", out.display());
}
