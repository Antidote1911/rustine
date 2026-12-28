#!/bin/bash
# À partir de dist/rustine.exe (./build.sh windows) : version portable et installateur, dans dist/.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
version=$(packaging/version.sh)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

files=$work/Rustine
mkdir -p "$files/docs"
cp dist/rustine.exe README.md README.fr.md TECHNICAL.md TECHNICAL.fr.md THIRD-PARTY.md "$files/"
cp LICENSE "$files/LICENSE.txt"
cp docs/manual.html "$files/docs/"
cp -r licenses "$files/"

(cd packaging && makensis -V2 -INPUTCHARSET UTF8 "-DVERSION=$version" "-DSOURCE=$files" "-DOUTPUT=$PWD/../dist/Rustine-$version-windows-x64-setup.exe" windows.nsi)

printf 'This file makes Rustine portable: settings and skins stay in the "data" folder, next to the program.\r\n' > "$files/portable.txt"
python3 -c 'import shutil, sys; shutil.make_archive(sys.argv[1], "zip", sys.argv[2], "Rustine")' "dist/Rustine-$version-windows-x64-portable" "$work"
ls -l dist/
