#!/bin/bash
# Tous les tests, en parallèle : ceux des crates, puis de vrais patchs. tests/run.sh [rustine]
set -u
cd "$(dirname "$(readlink -f "$0")")/.."
rustine=${1:-target/release/rustine}
cargo test --quiet --locked --workspace > /tmp/rustine-tests-$$ 2>&1
code=$?
[ $code = 0 ] && echo "ok   tests des crates" || { cat /tmp/rustine-tests-$$; echo "FAIL tests des crates"; }
rm -f /tmp/rustine-tests-$$

names=() pids=() logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT
start() { names+=("$*"); "tests/$1.sh" "$rustine" "${@:2}" > "$logs/${#pids[@]}" 2>&1 & pids+=($!); }
start patchers linux
start patchers windows
start loader linux
start loader win64
start loader win32
start protection 1
if command -v qemu-x86_64 > /dev/null; then start cpu
elif [ -n "${CI:-}" ]; then code=1; echo "FAIL cpu : qemu-user absent"
else echo "--   cpu : ignoré, qemu-user absent"; fi
for i in "${!pids[@]}"; do
    if wait "${pids[$i]}"; then echo "ok   ${names[$i]} ($(grep -c '^ok' "$logs/$i") vérifications)"
    else code=1; grep -v '^ok' "$logs/$i"; echo "FAIL ${names[$i]}"; fi
done
exit $code
