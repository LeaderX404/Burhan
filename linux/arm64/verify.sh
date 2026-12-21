#!/bin/sh
# Do not treat a cross-emitted ELF as an executed or self-hosted compiler.
set -eu
if [ "$#" != 1 ]; then
    echo 'Usage: sh linux/arm64/verify.sh CROSS_EMITTED_SEED' >&2
    exit 2
fi
here=$(CDPATH='' cd -P "$(dirname "$0")" && pwd)
root=$(CDPATH='' cd -P "$here/../.." && pwd)
seed=$(realpath "$1")
if [ "$(uname -s)" != Linux ] || [ "$(uname -m)" != aarch64 ]; then
    QEMU_AARCH64=${QEMU_AARCH64:-qemu-aarch64}
    command -v "$QEMU_AARCH64" >/dev/null || { echo 'ARM64 runner required' >&2; exit 1; }
    export QEMU_AARCH64
fi
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT HUP INT TERM
sh "$here/rebuild.sh" "$seed" "$out/g2"
sh "$here/rebuild.sh" "$out/g2/seed" "$out/g3"
cmp "$seed" "$out/g2/seed"
cmp "$out/g2/seed" "$out/g3/seed"
cmp "$out/g2/runtime.hex" "$out/g3/runtime.hex"
BURHAN_TEST_ARM64=1 BURHAN_TEST_SEED="$out/g3/seed" node --test "$root/tests/linux_runtime.test.mjs"
sha256sum "$seed" "$out/g2/seed" "$out/g3/seed"
