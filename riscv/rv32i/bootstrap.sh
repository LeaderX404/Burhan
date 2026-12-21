#!/bin/sh
# One-time cross bootstrap from the pinned Burhan Linux/i386 seed.
# All compiler, runtime and ELF bytes are emitted by Burhan programs.
set -eu
if [ "$#" -ne 1 ]; then echo 'Usage: sh riscv/rv32i/bootstrap.sh NEW_DIRECTORY' >&2; exit 2; fi
here=$(CDPATH='' cd -P "$(dirname "$0")" && pwd)
root=$(CDPATH='' cd -P "$here/../.." && pwd)
mkdir -- "$1"
out=$(CDPATH='' cd -P -- "$1" && pwd)
qemu=$(command -v "${QEMU_I386:-qemu-i386}")
run() { PATH=/not-present "$qemu" "$@"; }
run "$root/seed1" "$here/link_core.burhan" "$out/link-core"
run "$out/link-core" "$root" > "$out/core.burhan"
run "$root/seed1" "$out/core.burhan" "$out/core"
run "$root/seed1" "$here/link_runtime.burhan" "$out/link-runtime"
run "$out/link-runtime" "$root" > "$out/runtime.burhan"
run "$out/core" < "$out/runtime.burhan" > "$out/runtime.hex"
run "$root/seed1" "$here/link_seed.burhan" "$out/link-seed"
run "$out/link-seed" "$root" "$out/runtime.hex" > "$out/compiler.burhan"
run "$root/seed1" "$out/compiler.burhan" "$out/cross"
run "$out/cross" "$out/compiler.burhan" "$out/seed"
sha256sum "$out/seed"
