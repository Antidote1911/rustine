#!/bin/bash
# Fabrique de vrais patchs Linux et Windows et les exécute sur des fichiers témoins.
# patchers.sh <rustine> linux|windows ; chaque partie est indépendante.
export LC_ALL=C.UTF-8 # journal en anglais
set -u
rustine=$(readlink -f "$1") part=$2 src=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work" || exit 1
export XDG_CONFIG_HOME=$work/config XDG_DATA_HOME=$work/data
fails=0
check() { if eval "$1"; then echo "ok   $2"; else echo "FAIL $2 : $1"; fails=$((fails + 1)); fi; }

cat > p.rustine <<'J'
{"format":"rustine","version":1,"info":{"caption":"Test","application":"App 1.0"},"modules":[
 {"module":"searchReplace","target":"bin.dat","keepTime":true,"entries":[{"search":"DE AD ?? EF","replace":"?? ?? 00 ??","match":0}]},
 {"module":"offsetPatch","target":"off.dat","oldSize":"0x4","entries":[{"offset":"0x1","old":66,"new":88}]},
 {"module":"textPatch","target":"conf.ini","entries":[{"find":"^licence=.*$","replace":"licence=1","regex":true}]},
 {"module":"attachedFile","path":"sub/né.txt","data":"b2s="},
 {"module":"fileCheck","target":"absent.dat"},
 {"module":"event","when":0,"stop":false,"steps":2},
 {"module":"attachedFile","path":"skipped.txt","data":"b2s="}]}
J
prepare() {
    rm -rf t && mkdir t
    printf 'aa\xDE\xAD\x11\xEFzz' > t/bin.dat; touch -d '2001-02-03 04:05:06' t/bin.dat; chmod 640 t/bin.dat
    printf 'ABCD' > t/off.dat
    printf 'x=1\r\nlicence=0\r\ny=2\r\n' > t/conf.ini
}
verify() {
    check '[ "$(xxd -p t/bin.dat)" = 6161dead00ef7a7a ]' "$1 search & replace"
    check '[ "$(date -r t/bin.dat +%F)" = 2001-02-03 ]' "$1 date conservée"
    check '[ "$(cat t/off.dat)" = AXCD ] && [ "$(cat t/off.dat.bak)" = ABCD ]' "$1 offset et sauvegarde"
    check '[ "$(xxd -p t/conf.ini)" = "$(printf "x=1\r\nlicence=1\r\ny=2\r\n" | xxd -p)" ]' "$1 texte"
    check '[ "$(cat t/sub/né.txt)" = ok ]' "$1 fichier joint"
    check '[ ! -e t/skipped.txt ]' "$1 événement"
    check '! ls t | grep -q rustine-tmp' "$1 aucun reste"
}
restored() { # $1 : nom ; après /restore, tout est comme avant le patch
    check '[ "$(xxd -p t/bin.dat)" = 6161dead11ef7a7a ] && [ "$(cat t/off.dat)" = ABCD ]' "$1 restauration des octets"
    check '[ "$(xxd -p t/conf.ini)" = "$(printf "x=1\r\nlicence=0\r\ny=2\r\n" | xxd -p)" ]' "$1 restauration du texte"
    check '[ "$(date -r t/bin.dat +%F)" = 2001-02-03 ]' "$1 restauration de la date"
    check '[ ! -e t/sub/né.txt ] && ! ls t | grep -q "bak\|rustine-tmp"' "$1 fichier ajouté et sauvegardes retirés"
}
"$rustine" --build-linux patch --build-windows patch.exe p.rustine || { echo "FAIL création"; exit 1; }

if [ "$part" = linux ]; then
prepare
cp patch t/
(cd / && "$work/t/patch" /silent) > log; code=$?
check "[ $code = 0 ]" "linux code de sortie"
verify linux
check '[ "$(stat -c %a t/bin.dat)" = 640 ]' "linux droits conservés"
t/patch /silent /restore > log; code=$?
check "[ $code = 0 ]" "linux restauration"
restored linux
check '[ "$(stat -c %a t/bin.dat)" = 640 ]' "linux droits restaurés"
t/patch /silent /restore > log; code=$?
check "[ $code != 0 ] && grep -q 'No backup' log" "linux restauration sans sauvegarde signalée"
t/patch /silent > log; echo autre > t/sub/né.txt
t/patch /silent /restore > log; code=$?
check "[ $code != 0 ] && [ \"\$(cat t/sub/né.txt)\" = autre ]" "linux fichier ajouté puis modifié : gardé"
prepare; cp patch t/; t/patch /silent > log
t/patch --silent > log; code=$?
check "[ $code = 0 ] && grep -q 'ALREADY APPLIED, NOTHING TO DO' log" "linux second passage : déjà appliqué"
echo autre > t/sub/né.txt; t/patch --silent > log; code=$?
check "[ $code != 0 ] && [ \"\$(cat t/sub/né.txt)\" = autre ]" "linux fichier joint différent : non écrasé sans accord"
[ $fails = 0 ] || cat log
fi

if command -v upx > /dev/null; then
    "$rustine" --packer "upx -q -1 %s" --build-linux packed --build-windows packed.exe p.rustine
    check '[ $(stat -c %s packed) -lt $(stat -c %s patch) ] && [ $(stat -c %s packed.exe) -lt $(stat -c %s patch.exe) ]' "upx plus petit"
    if [ "$part" = linux ]; then
        prepare; cp packed t/; t/packed /silent > log; code=$?
        check "[ $code = 0 ]" "upx linux"
        verify "upx linux"
    fi
fi

# Modules venus des plugins de dUP 2, et icône.
cat > g.rustine <<J
{"format":"rustine","version":1,"info":{"icon":"$(base64 -w0 "$src/../crates/rustine-stub/resources/stub.ico")"},"modules":[
 {"module":"fileTime","target":"a.x","variable":"t"},
 {"module":"findNextFile","folder":"","name":"*.x","variable":"f","subfolders":true},
 {"module":"event","when":0,"stop":false,"steps":3},
 {"module":"searchReplace","target":"%f%","entries":[{"search":"41","replace":"42"}]},
 {"module":"event","when":2,"stop":false,"steps":3,"backward":true},
 {"module":"fileTime","target":"sub/b.x","variable":"t","write":true},
 {"module":"moveFile","source":"a.x","destination":"new/"},
 {"module":"deleteFile","target":"c.y"},
 {"module":"windowsCheck","build":7600},
 {"module":"event","when":0,"stop":false,"steps":2},
 {"module":"attachedFile","path":"windows.txt","data":"b2s="},
 {"module":"logMessage","text":"message %f%"}]}
J
plugins() { # $1 nom, $2... : commande
    local name=$1; shift
    rm -rf g; mkdir -p g/sub; printf A > g/a.x; printf A > g/sub/b.x; printf C > g/c.y; touch -d '2001-02-03 04:05:06' g/a.x
    cp gp gp.exe g/
    snapshot() { find "$1" -printf '%p %s %T@ %m\n' | sort; find "$1" -type f -exec md5sum {} + | sort; }
    before=$(snapshot g); "$@" /silent /simulate > log 2>&1; code=$?
    check '[ $code = 0 ] && [ "$(snapshot g)" = "$before" ]' "$name simulation, rien d'écrit"
    check 'grep -q "Deleted: .*c.y" log && grep -q "Modified: .*b.x" log && grep -q "Added: .*new.a.x" log' "$name simulation, liste des changements"
    "$@" /silent > log 2>&1; code=$?
    check "[ $code = 0 ]" "$name plugins, code de sortie"
    check '[ "$(cat g/new/a.x g/sub/b.x)" = BB ] && [ ! -e g/a.x ] && [ ! -e g/c.y ]' "$name boucle, déplacement, suppression"
    check '[ "$(date -r g/sub/b.x +%F)" = 2001-02-03 ]' "$name date copiée"
    check 'grep -q "message .*b.x" log' "$name message"
    before=$(snapshot g); "$@" /silent > log2 2>&1; code=$?
    check '[ $code = 0 ] && grep -q "ALREADY APPLIED" log2 && [ "$(snapshot g)" = "$before" ]' "$name relancé : déjà appliqué, rien d'écrit"
    [ $fails = 0 ] || cat log2
    "$@" /silent /restore > log2 2>&1; code=$?
    check "[ $code = 0 ]" "$name plugins, restauration"
    check '[ "$(cat g/a.x g/sub/b.x g/c.y)" = AAC ] && [ ! -e g/new/a.x ]' "$name fichiers remis"
    [ $fails = 0 ] || cat log log2
}
"$rustine" --build-linux gp --build-windows gp.exe g.rustine
# Destinations : cible, dossiers du système, dossier cherché, dossier demandé.
cat > d.rustine <<'J'
{"format":"rustine","version":1,"info":{},"modules":[
 {"module":"offsetPatch","target":"app/game.exe","entries":[{"offset":"0x0","old":65,"new":66}]},
 {"module":"setFolder","variable":"mods","contains":"pak.dir","ask":false,"entries":[{"from":0,"path":"absent"},{"from":0,"path":"app/game.exe","subfolder":"data\\\\v1"}]},
 {"module":"attachedFile","path":"plugins/fr/é.txt","data":"b2s=","to":2,"base":"app/game.exe"},
 {"module":"attachedFile","path":"new/m.txt","data":"b2s=","to":4,"base":"mods"},
 {"module":"attachedFile","path":"rustine-test/k.txt","data":"b2s=","to":3,"known":1},
 {"module":"attachedFile","path":"rustine-test/d.txt","data":"b2s=","to":3,"known":2},
 {"module":"attachedFile","path":"app/keep.txt","data":"b2s=","ifExists":3},
 {"module":"attachedFolder","path":"tree","to":2,"base":"app/game.exe","ifExists":4,"files":[
  {"path":"run.sh","data":"b2s=","executable":true},{"path":"a/é/x.txt","data":"b2s="}],"emptyFolders":["void"]}]}
J
destinations() { # $1 nom, $2 dossier des réglages, $3 données locales, $4... : commande
    local name=$1 config=$2 local_data=$3; shift 3
    rm -rf d; mkdir -p d/app/data/v1/pak.dir; printf A > d/app/game.exe; printf moi > d/app/keep.txt; cp dp dp.exe d/
    "$@" /silent > log 2>&1; code=$?
    check "[ $code = 0 ]" "$name destinations, code de sortie"
    check '[ "$(cat d/app/plugins/fr/é.txt d/app/data/v1/new/m.txt)" = okok ]' "$name à côté d'une cible, dossier cherché"
    check "[ \"\$(cat '$config/rustine-test/k.txt' '$local_data/rustine-test/d.txt')\" = okok ]" "$name dossiers du système"
    check '[ "$(cat d/app/tree/run.sh "d/app/tree/a/é/x.txt" "d/app/keep (1).txt" d/app/keep.txt)" = okokokmoi ] && [ -d d/app/tree/void ]' "$name dossier joint, fichier renommé"
    "$@" /silent /restore > log2 2>&1; code=$?
    check '[ "$(cd d/app && find . | sort | tr "\n" " ")" = ". ./data ./data/v1 ./data/v1/pak.dir ./game.exe ./keep.txt " ]' "$name dossiers créés enlevés, et eux seuls"
    check "[ $code = 0 ] && [ ! -e d/app/plugins/fr/é.txt ] && [ ! -e d/app/data/v1/new/m.txt ] && [ ! -e '$config/rustine-test' ] && [ ! -e '$local_data/rustine-test' ]" "$name destinations, restauration"
    [ $fails = 0 ] || cat log log2
}
"$rustine" --build-linux dp --build-windows dp.exe d.rustine || { echo "FAIL création"; exit 1; }
if [ "$part" = linux ]; then
mkdir -p home config; echo 'XDG_DOCUMENTS_DIR="$HOME/Mes documents"' > config/user-dirs.dirs
destinations linux "$work/config" "$work/data" d/dp
# En root, ce qui arrive chez un utilisateur lui appartient ; le reste est à root.
touch owned # AppArmor (Ubuntu) peut permettre unshare, mais pas chown
if unshare --map-root-user --map-auto chown 1:1 owned 2> /dev/null; then
    unshare --map-root-user --map-auto rm owned; mkdir -p own; cp dp own/
    unshare --map-root-user --map-auto env PKEXEC_UID= HOME="$work/own/home" XDG_CONFIG_HOME= XDG_DATA_HOME= bash -c '
        mkdir -p own/app/data/v1/pak.dir own/home/.config own/home/.local/share; printf A > own/app/game.exe; printf moi > own/app/keep.txt
        chown -R 1:1 own/app own/home
        own/dp /silent
        find own/app own/home ! \( -uid 1 -gid 1 \) | sed "s/^/autre : /"
        own/dp /silent /restore
        find own/app own/home ! \( -uid 1 -gid 1 \) | sed "s/^/autre : /"; rm -rf own/app own/home' > log 2>&1
    check 'grep -q "PATCHING DONE" log && grep -q "FILES RESTORED" log && ! grep -q "^autre" log' "linux root : fichiers rendus à l'utilisateur"
    [ $fails = 0 ] || cat log
else echo "pas d'espace de noms utilisateur : propriétaire des fichiers non vérifié"; fi
cat > q.rustine <<'J'
{"format":"rustine","version":1,"info":{},"modules":[
 {"module":"attachedFile","path":"1.txt","data":"b2s=","to":5},{"module":"attachedFile","path":"s/2.txt","data":"b2s=","to":5},
 {"module":"attachedFile","path":"3.txt","data":"b2s=","to":3,"known":3}]}
J
"$rustine" --build-linux qp q.rustine; mkdir -p asked
printf 'y\nasked\n' | HOME=$work/home ./qp /console > log 2>&1; code=$?
check '[ $code = 0 ] && [ "$(cat asked/1.txt asked/s/2.txt "home/Mes documents/3.txt")" = okokok ]' "linux dossier demandé une seule fois, Documents traduit"
printf 'y\n' | HOME=$work/home ./qp /console > log 2>&1
check 'grep -q "Patch already applied" log && ls "$work"/data/rustine/patches/*.txt > /dev/null' "linux dossier choisi mémorisé, patch reconnu"
HOME=$work/home ./qp /silent /restore > log 2>&1; code=$?
check '[ $code = 0 ] && [ ! -e asked/1.txt ] && [ ! -e asked/s ] && [ ! -e "$work/data/rustine" ]' "linux restauration sans reposer la question"
[ $fails = 0 ] || cat log
plugins linux g/gp
# Restauration : un dossier devenu protégé, et tout revient comme avant.
rm -rf g; mkdir -p g/sub; printf A > g/a.x; printf A > g/sub/b.x; printf C > g/c.y; cp gp g/; g/gp /silent > log 2>&1
chmod 555 g/new; before=$(find g -type f -exec md5sum {} + | sort)
g/gp /silent /restore > log 2>&1; code=$?
check '[ $code != 0 ] && grep -q "NOTHING CHANGED" log && [ "$(find g -type f -exec md5sum {} + | sort)" = "$before" ]' "linux restauration impossible : rien n'a changé"
chmod 755 g/new; g/gp /silent /restore > log 2>&1; code=$?
check '[ $code = 0 ] && [ "$(cat g/a.x g/sub/b.x g/c.y)" = AAC ]' "linux restauration réessayée"
for l in fr:"PATCH APPLIQUÉ":"FICHIERS D'ORIGINE RESTAURÉS" de:"PATCH ANGEWENDET":"ORIGINALDATEIEN WIEDERHERGESTELLT" es:"PARCHE APLICADO":"ARCHIVOS ORIGINALES RESTAURADOS"; do
    IFS=: read -r lang done restored <<< "$l"
    LC_ALL=$lang g/gp /silent > log 2>&1; LC_ALL=$lang g/gp /silent /restore >> log 2>&1
    check 'grep -q "$done" log && grep -q "$restored" log' "linux journal traduit : $lang"
done
(cd g && ./gp /silent /log ../journal.txt) > log 2>&1; g/gp /silent /restore /log /nulle/part.txt > log2 2>&1; code=$?
check '[ "$(tail -n +4 journal.txt)" = "$(cat log)" ] && [ -s log ] && sed -n 2p journal.txt | grep -q " - Rustine [0-9]"' "linux journal dans un fichier"
check '[ $code = 0 ] && grep -q "write /nulle/part.txt" log2' "linux journal impossible à écrire"
[ $fails = 0 ] || cat log
mkdir -p ro/app; cp dp ro/; printf A > ro/app/game.exe; mkdir -p ro/app/data/v1/pak.dir; chmod 555 ro/app
ro/dp /silent /simulate > log 2>&1; code=$?
check "[ $code != 0 ] && grep -q 'No write access in .*app' log" "linux simulation : dossier protégé signalé"
chmod 755 ro/app
check '[ ! -e g/windows.txt ]' "linux version de Windows"
echo "$fails échec(s)"
[ $fails = 0 ]
exit
fi

if command -v x86_64-w64-mingw32-windres > /dev/null; then
    x86_64-w64-mingw32-windres -J coff -O rc gp.exe gp.rc
    check '[ $(grep -ciE "^[0-9]+ (ICON|GROUP_ICON|3|14)|RT_ICON|GROUP_ICON" gp.rc) -ge 2 ] && grep -qi manifest gp.rc' "icône : ressources relues par windres"
fi

if command -v wine > /dev/null; then
    export WINEPREFIX=$work/wine WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml=;winemenubuilder.exe=d" DISPLAY=
    prepare
    cp patch.exe t/
    wine t/patch.exe /silent > log 2>&1; code=$?
    check "[ $code = 0 ]" "windows code de sortie"
    verify windows
    wine t/patch.exe /silent /restore > log 2>&1; code=$?
    check "[ $code = 0 ]" "windows restauration"
    restored windows
    if [ -e packed.exe ]; then
        prepare; cp packed.exe t/; wine t/packed.exe /silent > log 2>&1; code=$?
        check "[ $code = 0 ]" "upx windows"
        verify "upx windows"
    fi
    plugins windows wine g/gp.exe
    rm -rf j; mkdir j; cp gp.exe j/; (cd j && wine ./gp.exe /silent /simulate /log j.txt) > log 2>/dev/null
    tr -d '\r' < j/j.txt > j/unix.txt
    check '[ "$(tail -n +4 j/unix.txt)" = "$(tr -d "\r" < log)" ] && grep -q "Windows 1.*Rustine" j/unix.txt && [ $(($(wc -c < j/j.txt) - $(wc -c < j/unix.txt))) = $(wc -l < j/unix.txt) ]' "windows journal dans un fichier"
    # Pas « Documents » : wine le relie au vrai dossier de l'utilisateur.
    appdata=$(echo "$work"/wine/drive_c/users/*/AppData | tr ' ' '\n' | grep -vE "/(Public|Default)/" | head -n 1)
    destinations windows "$appdata/Roaming" "$appdata/Local" wine d/dp.exe
    # Mémoire du dossier choisi : même projet, donc même fichier que sous Linux, avec un chemin Windows.
    echo '{"format":"rustine","version":1,"info":{},"modules":[{"module":"attachedFile","path":"s/w.txt","data":"b2s=","to":5}]}' > w.rustine
    "$rustine" --build-linux wp --build-windows wp.exe w.rustine; mkdir -p "$appdata/Local/rustine/patches" chosen
    printf 'y\nchosen\n' | ./wp /console > log 2>&1
    for m in "$work"/data/rustine/patches/*.txt; do
        printf '[install]\nfolder\tZ:%s\n' "$(echo "$work/chosen" | tr / '\\')" > "$appdata/Local/rustine/patches/${m##*/}"
    done
    there=$(ls chosen/s/w.txt); wine wp.exe /silent /restore > log 2>&1; code=$?
    check '[ $code = 0 ] && [ -n "$there" ] && [ -z "$(ls -A chosen)" ] && [ ! -e "$appdata/Local/rustine" ]' "windows dossier choisi mémorisé"
    [ $fails = 0 ] || cat log
    ./wp /silent /restore > /dev/null 2>&1; rm -rf "$work/data/rustine"
    if command -v upx > /dev/null; then
        "$rustine" --packer "upx -q -1 %s" --build-windows gp.exe g.rustine
        plugins "windows upx" wine g/gp.exe
    fi
    cat > r.rustine <<'J'
{"format":"rustine","version":1,"info":{},"modules":[
 {"module":"registryPatch","resolveEnv":true,"text":"REGEDIT4\n[HKEY_CURRENT_USER\\Software\\RustineTest]\n\"dir\"=\"C:\\\\Dir\\\\app.exe\"\n\"n\"=dword:0000002a\n\"v\"=\"%rustine_cmd_var%\"\n"},
 {"module":"registryCheck","key":"HKEY_CURRENT_USER\\Software\\RustineTest","value":"n","query":4,"expected":"42"},
 {"module":"registryPaths","entries":[{"variable":"where","key":"HKCU\\Software\\RustineTest","value":"dir","trim":true}]},
 {"module":"registryCheck","key":"HKCU\\Software\\RustineTest","value":"v","query":4,"expected":"été"},
 {"module":"attachedFile","path":"%where%\\out.txt","data":"b2s=","attributes":{"readonly":true}},
 {"module":"registryPatch","text":"REGEDIT4\n[-HKEY_CURRENT_USER\\Software\\RustineTest]\n"},
 {"module":"registryCheck","key":"HKCU\\Software\\RustineTest","query":1}]}
J
    "$rustine" --build-windows r.exe r.rustine
    wine r.exe /silent /setvar été > log 2>&1; code=$?
    check "[ $code = 0 ]" "windows registre"
    check '[ "$(cat wine/drive_c/Dir/out.txt)" = ok ]' "windows chemin lu dans le registre"
    [ $fails = 0 ] || cat log
    wineserver -k
else echo "wine absent : patch Windows non exécuté"; fi
echo "$fails échec(s)"
[ $fails = 0 ]
