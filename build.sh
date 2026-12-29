#!/bin/bash
# Compile Rustine. Les actions s'enchaînent : ./build.sh test run
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"

usage() {
    cat <<'T'
Usage : ./build.sh [action...]
  (rien)     compile les modèles de patchs, puis le studio
  test       compile puis lance tous les tests
  run        compile puis ouvre Rustine
  install    compile puis installe dans ~/.local (ou PREFIX=/usr/local)
  windows    compile aussi le studio pour Windows, dans dist/ (seul : sans celui de Linux)
  stubs      seulement les modèles de patchs
  --linux    sans le modèle Windows (MinGW-w64 inutile)
  --help     cette aide
T
}

exe=0 test=0 run=0 install=0 stubs=0 windows=1
for a in "$@"; do
    case $a in
        test) test=1 ;;
        run) run=1 ;;
        install) install=1 ;;
        windows) exe=1 ;;
        stubs) stubs=1 ;;
        --linux) windows=0 ;;
        -h | --help) usage; exit ;;
        *) echo "Action inconnue : $a" >&2; usage >&2; exit 2 ;;
    esac
done

# Les programmes partent sur d'autres ordinateurs : jamais d'options propres à ce processeur (target-cpu=native).
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS
generic="-C target-cpu=x86-64"

# Le modèle Linux est statique : il marche sur toutes les distributions. musl est fournie par Rust ; la glibc du système
# peut être compilée pour un processeur récent (dépôts x86-64-v3, v4, znver4), et le patch planterait sur les autres.
linux=x86_64-unknown-linux-musl mingw=x86_64-pc-windows-gnu
stub() { # $1 cible, $2 fichier compilé, $3 nom du modèle
    cargo build --quiet --locked --profile stub -p rustine-stub --target "$1"
    mkdir -p stubs
    cmp -s "target/$1/stub/$2" "stubs/$3" || cp "target/$1/stub/$2" "stubs/$3"
}
if ! rustc --print target-libdir --target $linux | xargs test -d; then
    echo "Manquant : « rustup target add $linux »" >&2
    exit 1
fi
CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS="$generic -C target-feature=+crt-static -C relocation-model=static" stub $linux rustine-stub stub-linux
if [ $windows = 1 ]; then
    if ! command -v x86_64-w64-mingw32-gcc > /dev/null || ! rustc --print target-libdir --target $mingw | xargs test -d; then
        echo "Manquant : mingw-w64-gcc et « rustup target add $mingw » (ou --linux)" >&2
        exit 1
    fi
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="$generic -C target-feature=+crt-static" stub $mingw rustine-stub.exe stub-windows.exe
fi
[ $stubs = 1 ] && exit

[ "$*" = windows ] || cargo build --quiet --locked --release -p rustine
if [ $exe = 1 ]; then
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="$generic -C target-feature=+crt-static" cargo build --quiet --locked --release -p rustine --target $mingw
    install -D target/$mingw/release/rustine.exe dist/rustine.exe
    echo "Prêt : $PWD/dist/rustine.exe"
fi
if [ $test = 1 ]; then tests/run.sh; fi
if [ $install = 1 ]; then
    prefix=${PREFIX:-$HOME/.local}
    install -Dm755 target/release/rustine "$prefix/bin/rustine"
    install -Dm644 packaging/rustine.desktop "$prefix/share/applications/rustine.desktop"
    install -Dm644 crates/rustine/resources/icon.png "$prefix/share/icons/hicolor/256x256/apps/rustine.png"
fi
[ "$*" = windows ] || echo "Prêt : $PWD/target/release/rustine"
if [ $run = 1 ]; then exec target/release/rustine; fi
