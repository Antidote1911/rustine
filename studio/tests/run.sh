#!/bin/bash
# Les tests de la fenêtre, sans écran, chacun dans son processus. run.sh [studio-tests]
set -u
tests=$(readlink -f "${1:-$(dirname "$0")/../../target/studio/studio-tests}")
export QT_QPA_PLATFORM=offscreen
one() {
    log=$(timeout 40 "$0" "$1" -nocrashhandler 2>&1) && echo "ok   $1" && exit
    echo "FAIL $1"; grep -vE '^(PASS|QWARN|Config|Totals|\*\*\*)' <<< "$log"; exit 1
}
export -f one
"$tests" -functions | tr -d '()' | xargs -P "$(($(nproc) / 2 + 1))" -I{} bash -c 'one "$1"' "$tests" {}
