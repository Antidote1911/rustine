#!/bin/bash
# Un patch Linux doit marcher sur tout processeur x86-64, pas seulement sur celui qui l'a compilé :
# on l'exécute sur un processeur émulé sans AVX. cpu.sh <rustine> ; demande qemu-user.
export LC_ALL=C.UTF-8 # journal en anglais
set -u
rustine=$(readlink -f "$1")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work" || exit 1
export XDG_CONFIG_HOME=$work/config XDG_DATA_HOME=$work/data
fails=0
check() { if eval "$1"; then echo "ok   $2"; else echo "FAIL $2 : $1"; fails=$((fails + 1)); fi; }

cat > p.rustine <<'J'
{"format":"rustine","version":1,"info":{"caption":"CPU"},"modules":[
 {"module":"searchReplace","target":"bin.dat","entries":[{"search":"DE AD ?? EF","replace":"?? ?? 00 ??"}]},
 {"module":"textPatch","target":"conf.ini","entries":[{"find":"^licence=.*$","replace":"licence=1","regex":true}]},
 {"module":"attachedFile","path":"sub/ok.txt","data":"b2s="}]}
J
"$rustine" --build-linux plain p.rustine && "$rustine" --protect --build-linux protected p.rustine > /dev/null || { echo "FAIL création"; exit 1; }
for cpu in qemu64 Nehalem Haswell; do # sans AVX, sans AVX, AVX2 sans AVX-512
    for patch in plain protected; do
        rm -rf t && mkdir t && cp $patch t/patch
        { head -c 100000 /dev/zero; printf '\xDE\xAD\x11\xEF'; } > t/bin.dat
        printf 'x=1\nlicence=0\n' > t/conf.ini
        before=$(md5sum t/bin.dat t/conf.ini)
        qemu-x86_64 -cpu $cpu t/patch /silent > log 2>&1; code=$?
        check "[ $code = 0 ]" "$cpu $patch code de sortie"
        check '[ "$(tail -c 4 t/bin.dat | xxd -p)" = dead00ef ] && grep -qx licence=1 t/conf.ini && [ "$(cat t/sub/ok.txt)" = ok ]' "$cpu $patch appliqué"
        qemu-x86_64 -cpu $cpu t/patch /silent /restore >> log 2>&1; code=$?
        check '[ $code = 0 ] && [ "$(md5sum t/bin.dat t/conf.ini)" = "$before" ] && [ ! -e t/sub ]' "$cpu $patch restauré"
        [ $fails = 0 ] || { cat log; exit 1; }
    done
done
