#!/bin/bash
# Télécharge le Qt officiel, livré avec le studio, et écrit son dossier : qt.sh linux|windows
set -euo pipefail
version=6.10.1
kits=$(readlink -f "$(dirname "$(readlink -f "$0")")/..")/target/qt
case $1 in
    linux) kit=(linux desktop $version linux_gcc_64 --archives qtbase qtsvg qttranslations icu) folder=gcc_64 ;;
    windows) kit=(windows desktop $version win64_llvm_mingw --archives qtbase qtsvg qttranslations MinGW) folder=llvm-mingw_64 ;;
    *) echo "Usage : qt.sh linux|windows" >&2; exit 2 ;;
esac
if [ ! -e "$kits/$version/$folder/.ready" ]; then
    aqt=(aqt)
    if ! command -v aqt > /dev/null; then
        command -v uvx > /dev/null || { echo "Manquant : aqt ou uv, pour télécharger Qt" >&2; exit 1; }
        aqt=(uvx --from aqtinstall==3.3.0 aqt)
    fi
    echo "Téléchargement de Qt $version ($1)..." >&2
    mkdir -p "$kits"
    (cd "$kits" && "${aqt[@]}" install-qt "${kit[@]}" -O "$kits") > "$kits/$1.log" 2>&1 || { cat "$kits/$1.log" >&2; exit 1; }
    touch "$kits/$version/$folder/.ready"
fi
echo "$kits/$version/$folder"
