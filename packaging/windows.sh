#!/bin/bash
# À partir de dist/windows (./build.sh windows) : version portable et installateur, dans dist/.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
version=$(packaging/version.sh)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

files=$work/Rustine
mkdir -p "$files/docs"
cp -r dist/windows/* "$files/"
cp README.md README.fr.md TECHNICAL.md TECHNICAL.fr.md THIRD-PARTY.md "$files/"
cp LICENSE "$files/LICENSE.txt"
cp docs/manual.html "$files/docs/"
cp -r licenses "$files/"

# Le désinstalleur n'enlève que les fichiers livrés, puis les dossiers restés vides.
(cd "$files" && find . -type f -printf '  Delete "$INSTDIR/%P"\n' && find . -mindepth 1 -depth -type d -printf '  RMDir "$INSTDIR/%P"\n') | tr / '\\' > "$work/files.nsh"

(cd packaging && makensis -V2 -INPUTCHARSET UTF8 "-DVERSION=$version" "-DSOURCE=$files" "-DFILELIST=$work/files.nsh" "-DOUTPUT=$PWD/../dist/Rustine-$version-windows-x64-setup.exe" windows.nsi)

printf 'This file makes Rustine portable: settings and skins stay in the "data" folder, next to the program.\r\n' > "$files/portable.txt"
python3 -c 'import shutil, sys; shutil.make_archive(sys.argv[1], "zip", sys.argv[2], "Rustine")' "dist/Rustine-$version-windows-x64-portable" "$work"
ls -l dist/
