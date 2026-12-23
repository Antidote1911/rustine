#!/bin/bash
# Loaders lancés sur de vrais programmes : Linux, Windows 64 et 32 bits, compressés, bibliothèque tardive.
# loader.sh <rustine> linux|win64|win32 ; chaque partie est indépendante.
export LC_ALL=C.UTF-8 # journal en anglais
set -u
rustine=$(readlink -f "$1") part=$2 src=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work" || exit 1
export XDG_CONFIG_HOME=$work/config XDG_DATA_HOME=$work/data
fails=0
check() { if eval "$1"; then echo "ok   $2"; else echo "FAIL $2 : $1"; fails=$((fails + 1)); fi; }
# $1 programme, $2 bibliothèque (vide : aucune), $3 octets cherchés dans le programme, $4 délai
project() {
    local late=
    [ -n "$2" ] && late=',{"library":"'$2'","search":"34 12 AD 5E","replace":"78 56 ?? ??"}'
    cat <<J
{"format":"rustine","version":1,"info":{"caption":"L","loader":true},"modules":[
 {"module":"loader","target":"$1","parameters":"\"a b\"","timeout":$4,"wait":true,"entries":[{"search":"$3","replace":"11 11 ?? ??"}$late]}]}
J
}
# $1 nom, $2 loader (commande), $3 dossier
works() {
    rm -f "$3/out.txt"
    (cd / && "${run[@]}" "$2" /silent 'c "d') > "$3/log" 2>&1; local code=$?
    check "[ $code = 0 ]" "$1 code de sortie"
    check "[ \"\$(cat $3/out.txt)\" = '5EAD1111 5EAD5678 [a b] [/silent] [c \"d]' ]" "$1 mémoire modifiée, arguments transmis"
    [ $fails = 0 ] || cat "$3/log" "$3/out.txt"
}

if [ "$part" = linux ]; then
mkdir lin
cc -O1 -o lin/app "$src/victim.c" -ldl && cc -O1 -shared -fPIC -DLIBRARY -o lin/liblate.so "$src/victim.c" || exit 1
sum=$(md5sum < lin/app)
project app 'liblate*' "21 43 AD 5E" 10 > l.rustine
project app '' "99 99 AD 5E" 0 > bad.rustine
"$rustine" --build-linux lin/loader l.rustine && "$rustine" --build-linux lin/bad bad.rustine || { echo "FAIL création"; exit 1; }
run=(env -u DISPLAY -u WAYLAND_DISPLAY) # aucune fenêtre d'erreur
works linux "$work/lin/loader" "$work/lin"
check '[ "$(md5sum < lin/app)" = "$sum" ]' "linux fichier intact"
rm -f lin/out.txt; "${run[@]}" lin/bad > log 2>&1; code=$?
check "[ $code = 1 ] && grep -q 'not found' log" "linux octets absents : échec signalé"
check '[ "$(cat lin/out.txt)" = "5EAD4321 5EAD1234 [a b]" ]' "linux octets absents : programme lancé quand même"
echo '#!/bin/sh' > lin/app; "${run[@]}" lin/loader > log 2>&1; code=$?
check "[ $code = 1 ] && grep -q ELF log" "linux script refusé"
echo "$fails échec(s)"
[ $fails = 0 ]
exit
fi

windows() { # $1 nom, $2 compilateur
    mkdir "$1"
    "$2" -O1 -o "$1/app.exe" "$src/victim.c" && "$2" -O1 -shared -DLIBRARY -o "$1/late.dll" "$src/victim.c" || return
    cp win.exe "$1/loader.exe"
    works "$1" "$work/$1/loader.exe" "$work/$1"
    if command -v upx > /dev/null; then
        upx -q -1 "$1/app.exe" > /dev/null
        works "$1 compressé" "$work/$1/loader.exe" "$work/$1"
    fi
}
if command -v wine > /dev/null; then
    export WINEPREFIX=$work/wine WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml=;winemenubuilder.exe=d"
    project app.exe late.dll "21 43 AD 5E" 10 > w.rustine
    "$rustine" --build-windows win.exe w.rustine
    export DISPLAY=
    run=(wine)
    compiler=x86_64-w64-mingw32-gcc
    [ "$part" = win32 ] && compiler=i686-w64-mingw32-gcc
    if command -v $compiler > /dev/null; then windows "$part" $compiler; else echo "$compiler absent : $part non testé"; fi
    wineserver -k
else echo "wine absent : loader Windows non exécuté"; fi
echo "$fails échec(s)"
[ $fails = 0 ]
