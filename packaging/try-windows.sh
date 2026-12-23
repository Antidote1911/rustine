#!/bin/bash
# Sur un vrai Windows (Git Bash) : essaie la version portable, un patch, et l'installateur de dist/.
set -euo pipefail
export MSYS_NO_PATHCONV=1 # sinon /S deviendrait un chemin
cd "$(dirname "$0")/.."
setup=$PWD/$(echo dist/*-setup.exe) zip=$(echo dist/*-portable.zip)
work=$(mktemp -d)
ok() { echo "ok   $1"; }

/c/Windows/System32/tar.exe -xf "$(cygpath -w "$zip")" -C "$(cygpath -w "$work")"
cd "$work"
rustine=$work/Rustine/rustine.exe
"$rustine" --version | grep -q '^rustine ' && ok "version portable"

printf 'abcDEF' > cible.bin
cat > p.rustine <<'J'
{"format":"rustine","version":1,"info":{},"modules":[
{"module":"searchReplace","target":"cible.bin","entries":[{"search":"44 ?? 46","replace":"58 ?? 5A","match":0}]},
{"module":"attachedFile","path":"sous/é.txt","data":"b2s="},
{"module":"windowsCheck"}]}
J
# À part : le registre n'est pas restauré, et Restaurer le signale par un échec.
cat > r.rustine <<'J'
{"format":"rustine","version":1,"info":{},"modules":[
{"module":"registryPatch","text":"REGEDIT4\n\n[HKEY_CURRENT_USER\\Software\\RustineEssai]\n\"a\"=\"b\"\n"}]}
J
"$rustine" --protect --build-windows patch.exe p.rustine | sha256sum --check --quiet && ok "patch signé créé"
./patch.exe /silent /log log.txt || { cat log.txt; exit 1; }
[ "$(cat cible.bin)" = abcXEZ ] && [ "$(cat sous/é.txt)" = ok ] && ok "patch appliqué"
"$rustine" --build-windows registre.exe r.rustine
./registre.exe /silent
reg query 'HKCU\Software\RustineEssai' /v a | grep -q REG_SZ && ok "registre"
reg delete 'HKCU\Software\RustineEssai' /f > /dev/null
./patch.exe /silent /restore /log log.txt || { cat log.txt; exit 1; }
[ "$(cat cible.bin)" = abcDEF ] && [ ! -e sous ] && ok "patch restauré"
printf '\0' | dd of=patch.exe bs=1 seek=5000 conv=notrunc status=none
if ./patch.exe /silent; then exit 1; else ok "patch modifié refusé"; fi

home=$(cygpath "$LOCALAPPDATA")/Programs/Rustine
menu=$(cygpath "$APPDATA")/Microsoft/Windows/Start\ Menu/Programs/Rustine.lnk
desktop=$(cygpath "$(powershell -NoProfile -Command '[Environment]::GetFolderPath("Desktop")' | tr -d '\r')")/Rustine.lnk
key='HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustine'
"$setup" /S
"$home/rustine.exe" --version > /dev/null && [ -f "$menu" ] && [ -f "$desktop" ] && reg query "$key" > /dev/null && ok "installation"
"$setup" /S /NODESKTOP /NOMENU
[ ! -e "$menu" ] && [ ! -e "$desktop" ] && ok "sans raccourcis"
"$home/uninstall.exe" /S
for _ in $(seq 30); do [ -e "$home" ] || break; sleep 1; done
[ ! -e "$home" ] && ! reg query "$key" 2> /dev/null && ok "désinstallation"
