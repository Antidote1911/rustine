#!/bin/bash
# Le studio pour Windows, depuis Linux : dist/windows/ contient le programme et ce qu'il lui faut de Qt.
# Normalement lancé par « ../build.sh windows ».
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
qt=$(studio/qt.sh windows)
host=$(studio/qt.sh linux) # le même Qt des deux côtés : celui de Linux fournit moc et rcc
kits=$PWD/target/qt

# Le compilateur : de la même famille que celui de Qt, qui ne s'accorde pas avec le GCC des distributions.
release=20261215
export LLVM_MINGW=$kits/llvm-mingw-$release
if [ ! -e "$LLVM_MINGW/.ready" ]; then
    echo "Téléchargement de llvm-mingw $release..."
    archive=llvm-mingw-$release-ucrt-ubuntu-22.04-x86_64.tar.xz
    curl -fsSL --retry 3 -o "$kits/$archive" "https://github.com/mstorsjo/llvm-mingw/releases/download/$release/$archive"
    echo "7f4e94c4c3a22644d55d161c15c3c0cb4aae2373a83af87e460bb8c0af7058be  $kits/$archive" | sha256sum --check --quiet
    mkdir -p "$LLVM_MINGW"
    tar -xf "$kits/$archive" -C "$LLVM_MINGW" --strip-components=1
    rm "$kits/$archive"
    touch "$LLVM_MINGW/.ready"
fi
rust=x86_64-pc-windows-gnullvm
rustc --print target-libdir --target $rust | xargs test -d || { echo "Manquant : « rustup target add $rust »" >&2; exit 1; }
# Seulement pour cette cible : le modèle de patch Windows garde son propre compilateur.
export CC_x86_64_pc_windows_gnullvm=$LLVM_MINGW/bin/x86_64-w64-mingw32-clang
export CXX_x86_64_pc_windows_gnullvm=$LLVM_MINGW/bin/x86_64-w64-mingw32-clang++
export AR_x86_64_pc_windows_gnullvm=$LLVM_MINGW/bin/llvm-ar
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=$CC_x86_64_pc_windows_gnullvm

cmake -S studio -B target/studio-windows -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_TOOLCHAIN_FILE="$PWD/studio/mingw.cmake" \
    -DCMAKE_PREFIX_PATH="$qt" -DCMAKE_FIND_ROOT_PATH="$qt" -DQT_HOST_PATH="$host" > target/studio-windows.log ||
    { cat target/studio-windows.log >&2; exit 1; }
cmake --build target/studio-windows

out=dist/windows
rm -rf $out
mkdir -p $out/{platforms,styles,imageformats,iconengines,translations}
cp target/studio-windows/rustine.exe "$qt"/bin/{Qt6Core,Qt6Gui,Qt6Widgets,Qt6Svg}.dll "$LLVM_MINGW"/x86_64-w64-mingw32/bin/{libc++,libunwind,libwinpthread-1}.dll $out/
cp "$qt"/plugins/platforms/qwindows.dll $out/platforms/
cp "$qt"/plugins/styles/*.dll $out/styles/
cp "$qt"/plugins/imageformats/{qsvg,qico,qjpeg}.dll $out/imageformats/
cp "$qt"/plugins/iconengines/qsvgicon.dll $out/iconengines/
cp "$qt"/translations/qtbase_fr.qm $out/translations/
printf '[Paths]\nPrefix = .\nPlugins = .\nTranslations = translations\n' > $out/qt.conf
echo "Prêt : $PWD/$out/rustine.exe"
