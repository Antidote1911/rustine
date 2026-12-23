#!/bin/bash
# Les modifications du fichier ne doivent provoquer ni application, ni restauration.
export LC_ALL=C.UTF-8 # journal en anglais
set -euo pipefail
rustine=$(readlink -f "$1") windows=$2 stubs=$(cd "$(dirname "$0")/../stubs" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
export XDG_CONFIG_HOME=$work/config XDG_DATA_HOME=$work/data
cp "$stubs/stub-linux" .
cat > p.rustine <<'J'
{"format":"rustine","version":1,"info":{"caption":"Integrity test"},"modules":[
 {"module":"logMessage","text":"signed test message"},
 {"module":"attachedFile","path":"result.txt","data":"b2s="}]}
J
targets=(--build-linux patch)
if [[ $windows == 1 ]]; then targets+=(--build-windows patch.exe); fi
extensions=("")
if [[ $windows == 1 ]] && command -v wine >/dev/null; then
    extensions+=(".exe")
    export WINEPREFIX=$work/wine WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml=;winemenubuilder.exe=d" DISPLAY=
fi

# La protection est indépendante du projet et désactivée par défaut.
"$rustine" --build-linux plain p.rustine > hashes
[[ ! -s hashes && $(tail -c 8 plain) == RUSTINE1 ]]
grep -aq 'signed test message' plain   # sans protection : script en clair
./plain /silent
./plain /silent /restore
"$rustine" --protect --build-linux $'copie \\ été\n2' p.rustine > hashes
sha256sum --check hashes

# Un mauvais modèle ne doit jamais provoquer un export sans protection.
mkdir invalid
sed 's/RUSTINE-Ed25519/XXXXXXX-Ed25519/' stub-linux > invalid/stub-linux
if RUSTINE_STUBS=invalid "$rustine" --protect --build-linux unexpected p.rustine; then exit 1; fi
[[ ! -e unexpected ]]

generate() {
    "$rustine" --protect "${targets[@]}" "$@" p.rustine > hashes
    [[ $(wc -l < hashes) == $((1 + windows)) ]]
    sha256sum --check hashes
}

reject() {
    local code=0
    "${run[@]}" "./bad$ext" /silent "$@" > log 2>&1 || code=$?
    if [[ $code != 1 ]] || ! grep -q 'integrity check failed' log || grep -q 'signed test message' log; then
        cat log
        echo "FAIL: $test ($file)"
        exit 1
    fi
    echo "ok   $test ($file)"
}

exercise() {
    local ext=$1 file=patch$1 test offset
    local run=()
    local cases=(projet taille signature troncature ajout)
    if [[ $2 == plain ]]; then cases+=(modèle); fi
    if [[ -n $ext ]]; then run=(wine); fi
    "${run[@]}" "./$file" /silent
    [[ $(cat result.txt) == ok ]]
    test="signature absente en restauration"
    cp "$file" "bad$ext"
    truncate -s -64 "bad$ext"
    reject /restore
    [[ $(cat result.txt) == ok ]]
    "${run[@]}" "./$file" /silent /restore
    [[ ! -e result.txt ]]
    for test in "${cases[@]}"; do
        cp "$file" "bad$ext"
        case $test in
            modèle) # Un caractère de texte du modèle, hors du projet embarqué.
                offset=$(grep -aob 'The file is damaged' "$file" | head -n 1 | cut -d: -f1)
                printf X | dd of="bad$ext" bs=1 seek="$offset" conv=notrunc status=none ;;
            projet) # Deux octets du script chiffré, juste avant l'empreinte et la signature.
                printf XY | dd of="bad$ext" bs=1 seek="$(($(stat -c %s "$file") - 64 - 16 - 2))" conv=notrunc status=none ;;
            taille) printf 'XXXXXXXX' | dd of="bad$ext" bs=1 seek="$(($(stat -c %s "$file") - 80))" conv=notrunc status=none ;;
            signature) truncate -s -64 "bad$ext"; head -c 64 /dev/zero >> "bad$ext" ;;
            troncature) truncate -s -1 "bad$ext" ;;
            ajout) printf X >> "bad$ext" ;;
        esac
        reject
        [[ ! -e result.txt ]]
    done
}

generate
! grep -aq 'signed test message' patch  # avec protection : script chiffré
cp patch first
generate
if cmp -s first patch; then echo "Clé réutilisée"; exit 1; fi
for ext in "${extensions[@]}"; do exercise "$ext" plain; done

if command -v upx >/dev/null; then
    generate --packer "upx -q -1 %s"
    for ext in "${extensions[@]}"; do exercise "$ext" packed; done
fi
if (( ${#extensions[@]} > 1 )); then wineserver -k; fi
