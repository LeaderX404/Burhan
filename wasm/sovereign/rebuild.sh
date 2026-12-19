#!/bin/sh
set -eu
if [ "$#" -ne 2 ]; then
    echo 'Usage: sh wasm/sovereign/rebuild.sh SEED NEW_DIRECTORY' >&2
    exit 2
fi
here=$(CDPATH='' cd -P "$(dirname "$0")" && pwd)
root=$(CDPATH='' cd -P "$here/../.." && pwd)
seed=$(realpath "$1")
mkdir -- "$2"
out=$(CDPATH='' cd -P -- "$2" && pwd)
node=$(command -v "${NODE:-node}")
case "$node" in /*) ;; *) node="$PWD/$node";; esac
run() { PATH=/not-present "$node" "$here/run.mjs" "$@"; }
run "$seed" "$here/link_core.burhan" "$out/link-core.wasm"
run "$out/link-core.wasm" "$root" > "$out/core.burhan"
run "$seed" "$out/core.burhan" "$out/core.wasm"
run "$seed" "$here/link_runtime.burhan" "$out/link-runtime.wasm"
run "$out/link-runtime.wasm" "$root" > "$out/runtime.burhan"
run "$out/core.wasm" < "$out/runtime.burhan" > "$out/runtime.parts"
run "$seed" "$here/link_seed.burhan" "$out/link-seed.wasm"
run "$out/link-seed.wasm" "$root" --bootstrap > "$out/bootstrap.burhan"
run "$out/link-seed.wasm" "$root" "$out/runtime.parts" > "$out/compiler.burhan"
run "$seed" "$out/bootstrap.burhan" "$out/bootstrap.wasm"
(cd "$out" && run ./bootstrap.wasm compiler.burhan seed.wasm)
