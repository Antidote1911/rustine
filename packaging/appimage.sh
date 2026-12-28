#!/bin/bash
# À partir de target/release/rustine (./build.sh) : l'AppImage, dans dist/.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
name=Rustine-$(packaging/version.sh)-x86_64.AppImage
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Outils à version et empreinte figées.
fetch() {
    curl -fsSL --retry 3 -o "$work/$1" "https://github.com/AppImage/$2"
    echo "$3  $work/$1" | sha256sum --check --quiet
    chmod +x "$work/$1"
}
fetch appimagetool appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
fetch runtime type2-runtime/releases/download/20251108/runtime-x86_64 \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

# Rien à embarquer : le studio n'a besoin que de la libc et des bibliothèques graphiques du système.
app=$work/AppDir
install -Dm755 target/release/rustine "$app/usr/bin/rustine"
install -Dm644 packaging/rustine.desktop "$app/usr/share/applications/rustine.desktop"
install -Dm644 crates/rustine/resources/icon.png "$app/usr/share/icons/hicolor/256x256/apps/rustine.png"
install -Dm644 -t "$app/usr/share/doc/rustine" LICENSE README.md README.fr.md TECHNICAL.md TECHNICAL.fr.md THIRD-PARTY.md docs/manual.html licenses/*
ln -s usr/bin/rustine "$app/AppRun"
ln -s usr/share/applications/rustine.desktop usr/share/icons/hicolor/256x256/apps/rustine.png "$app/"
ln -s rustine.png "$app/.DirIcon"
mkdir -p dist
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$work/appimagetool" --no-appstream --runtime-file "$work/runtime" "$app" "dist/$name"
