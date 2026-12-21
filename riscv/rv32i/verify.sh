#!/bin/sh
set -eu
here=$(CDPATH='' cd -P "$(dirname "$0")" && pwd)
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT HUP INT TERM
(cd "$here"; sha256sum -c SHA256SUMS)
sh "$here/rebuild.sh" "$here/seed1" "$out/g2"
sh "$here/rebuild.sh" "$out/g2/seed" "$out/g3"
cmp "$here/seed1" "$out/g2/seed"
cmp "$out/g2/seed" "$out/g3/seed"
cmp "$out/g2/runtime.hex" "$out/g3/runtime.hex"
sha256sum "$here/seed1" "$out/g2/seed" "$out/g3/seed"
echo "cmp = 0; all runtime and compiler bytes reproduced"
# QEMU is required for the independent numeric oracle even on a native machine.
node "$here/../../tests/rv32i_float.mjs" "$out/g3" "${QEMU_RISCV32:-qemu-riscv32}"
