#!/bin/sh
# Experimental cross-bootstrap from Linux/x86-64; use an ARM64 seed for native rebuild.
set -eu
if [ "$#" != 2 ]; then
    echo 'Usage: sh linux/arm64/rebuild.sh SEED NEW_DIRECTORY' >&2
    exit 2
fi
here=$(CDPATH='' cd -P "$(dirname "$0")" && pwd)
root=$(CDPATH='' cd -P "$here/../.." && pwd)
seed=$(realpath "$1")
# A cross-host seed must be executable on the build host; QEMU_AARCH64 is opt-in.
if [ -n "${QEMU_AARCH64:-}" ]; then
    runner=$(command -v "$QEMU_AARCH64") || exit 1
    run() { PATH=/not-present "$runner" "$@"; }
else
    run() { PATH=/not-present "$@"; }
fi
mkdir -- "$2"
out=$(CDPATH='' cd -P -- "$2" && pwd)
run "$seed" "$here/link_core.burhan" "$out/link-core"
run "$out/link-core" "$root" > "$out/core.burhan"
run "$seed" "$out/core.burhan" "$out/core"
run "$seed" "$here/link_runtime.burhan" "$out/link-runtime"
run "$out/link-runtime" "$root" > "$out/runtime.burhan"
run "$out/core" < "$out/runtime.burhan" > "$out/runtime.hex"
run "$seed" "$here/link_seed.burhan" "$out/link-seed"
run "$out/link-seed" "$root" --bootstrap > "$out/bootstrap.burhan"
run "$out/link-seed" "$root" "$out/runtime.hex" > "$out/compiler.burhan"
run "$seed" "$out/bootstrap.burhan" "$out/bootstrap"
(cd "$out" && run "$out/bootstrap" compiler.burhan seed)
