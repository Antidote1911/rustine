#!/bin/bash
# L'AppImage, dans dist/, avec le Qt officiel. ./build.sh doit avoir préparé les modèles de patchs.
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

# Compilé avec le Qt embarqué : celui du système peut être plus récent.
qt=$(studio/qt.sh linux)
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS
cmake -S studio -B target/studio-appimage -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_PREFIX_PATH="$qt" \
    -DCMAKE_BUILD_WITH_INSTALL_RPATH=ON -DCMAKE_INSTALL_RPATH='$ORIGIN/../lib' > "$work/cmake.log" || { cat "$work/cmake.log" >&2; exit 1; }
cmake --build target/studio-appimage --target rustine

app=$work/AppDir
install -Dm755 target/studio-appimage/rustine "$app/usr/bin/rustine"
printf '[Paths]\nPrefix = ..\nPlugins = plugins\nTranslations = translations\n' > "$app/usr/bin/qt.conf"
mkdir -p "$app"/usr/{lib,translations}
cp "$qt/translations/qtbase_fr.qm" "$app/usr/translations/"
# Pas le thème GTK : il chargerait tout GTK. Le portail donne les sélecteurs de fichiers du bureau.
for f in platforms/libq{xcb,wayland,offscreen}.so platformthemes/libqxdgdesktopportal.so imageformats/libq{svg,ico,jpeg}.so iconengines/libqsvgicon.so \
    platforminputcontexts/lib{compose,ibus}platforminputcontextplugin.so xcbglintegrations/libqxcb-{egl,glx}-integration.so \
    wayland-shell-integration/libxdg-shell.so wayland-decoration-client/libbradient.so wayland-graphics-integration-client/lib{qt-plugin-wayland-egl,dmabuf-server}.so; do
    install -Dm755 "$qt/plugins/$f" "$app/usr/plugins/$f"
done
# De Qt, tout ce qui sert ; du système, seulement les petites bibliothèques X11 souvent absentes. Le reste est partout.
find "$app/usr/bin/rustine" "$app/usr/plugins" -type f -exec env LD_LIBRARY_PATH="$qt/lib" ldd {} + > "$work/libs"
if grep 'not found' "$work/libs" >&2; then exit 1; fi
awk '$2 == "=>" { print $3 }' "$work/libs" | sort -u | while read -r lib; do
    case $lib in
        "$qt"/* | */libxcb-*.so.* | */libxkbcommon*.so.* | */libwayland-cursor.so.*) cp -L "$lib" "$app/usr/lib/" ;;
    esac
done
install -Dm644 packaging/rustine.desktop "$app/usr/share/applications/rustine.desktop"
install -Dm644 crates/rustine/resources/icon.png "$app/usr/share/icons/hicolor/256x256/apps/rustine.png"
install -Dm644 -t "$app/usr/share/doc/rustine" LICENSE README.md README.fr.md TECHNICAL.md TECHNICAL.fr.md THIRD-PARTY.md docs/manual.html licenses/*
ln -s usr/bin/rustine "$app/AppRun"
ln -s usr/share/applications/rustine.desktop usr/share/icons/hicolor/256x256/apps/rustine.png "$app/"
ln -s rustine.png "$app/.DirIcon"
mkdir -p dist
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$work/appimagetool" --no-appstream --runtime-file "$work/runtime" "$app" "dist/$name"
