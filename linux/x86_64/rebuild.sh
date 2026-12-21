#!/bin/sh
# Build native ELF64 with a previous native seed or the sovereign Wasm seed.
set -eu
if [ "$#" != 2 ]; then
    echo 'Usage: sh linux/x86_64/rebuild.sh SEED NEW_DIRECTORY' >&2
    exit 2
fi
here=$(CDPATH='' cd -P "$(dirname "$0")" && pwd)
root=$(CDPATH='' cd -P "$here/../.." && pwd)
seed=$(realpath "$1")
# The Wasm-seed execution path below remains an independent reference.
case "$seed" in
    *.wasm) ;;
    *) exec "$root/tools/burhan" rebuild "$seed" "$2" ;;
esac
mkdir -- "$2"
out=$(CDPATH='' cd -P -- "$2" && pwd)
case "$seed" in
    *.wasm)
        node=$(command -v "${NODE:-node}")
        suffix=.wasm
        run() { PATH=/not-present "$node" "$root/wasm/sovereign/run.mjs" "$@"; }
        ;;
    *)
        suffix=
        run() { PATH=/not-present "$@"; }
        ;;
esac
run "$seed" "$here/link_core.burhan" "$out/link-core$suffix"
run "$out/link-core$suffix" "$root" > "$out/core.burhan"
run "$seed" "$out/core.burhan" "$out/core$suffix"
run "$seed" "$here/link_runtime.burhan" "$out/link-runtime$suffix"
od -An -v -tx1 "$root/src/bin/bootstrap_compiler.bin" | tr -d ' \n' > "$out/stage1.hex"
run "$out/link-runtime$suffix" "$root" "$out/stage1.hex" > "$out/runtime.burhan"
run "$out/core$suffix" < "$out/runtime.burhan" > "$out/runtime.hex"
run "$seed" "$here/link_seed.burhan" "$out/link-seed$suffix"
run "$out/link-seed$suffix" "$root" --bootstrap > "$out/bootstrap.burhan"
run "$out/link-seed$suffix" "$root" "$out/runtime.hex" > "$out/compiler.burhan"
run "$seed" "$out/bootstrap.burhan" "$out/bootstrap$suffix"
(cd "$out" && run "$out/bootstrap$suffix" compiler.burhan seed)
