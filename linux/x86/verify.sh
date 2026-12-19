#!/bin/sh
# Reproduce the pinned Linux/i386 seed without any host language toolchain.
set -eu
if [ "$#" -gt 1 ]; then
    echo "Usage: sh linux/x86/verify.sh [NEW_DIRECTORY]" >&2
    exit 2
fi
here=$(CDPATH='' cd -P "$(dirname "$0")" && pwd)
root=$(CDPATH='' cd -P "$here/../.." && pwd)
(cd "$here" && sha256sum -c SHA256SUMS)
if [ "$#" = 1 ]; then
    mkdir -- "$1"
    out=$(CDPATH='' cd -P -- "$1" && pwd)
else
    out=$(mktemp -d)
    trap 'rm -rf -- "$out"' EXIT
fi
sh "$here/rebuild.sh" "$here/seed1" "$out/second"
cp "$out/second/seed" "$out/seed2"
cmp "$here/seed1" "$out/seed2"
sh "$here/rebuild.sh" "$out/seed2" "$out/third"
cp "$out/third/seed" "$out/seed3"
cmp "$out/seed2" "$out/seed3"
for file in link-core core.burhan core runtime.hex link-seed compiler.burhan bootstrap.burhan bootstrap; do
    cmp "$out/second/$file" "$out/third/$file"
done
cp "$out/third/compiler.burhan" "$out/compiler.burhan"
runner=
if [ -n "${QEMU_I386:-}" ]; then
    runner=$(command -v "$QEMU_I386") || { echo "Missing QEMU_I386: $QEMU_I386" >&2; exit 1; }
elif [ "${BURHAN_NATIVE_I386:-0}" != 1 ]; then
    runner=$(command -v qemu-i386 || command -v qemu-i386-static) || {
        echo 'Install qemu-i386 or set BURHAN_NATIVE_I386=1 on a compatible kernel.' >&2
        exit 1
    }
fi
run() {
    if [ -n "$runner" ]; then
        PATH=/not-present "$runner" "$@"
    else
        PATH=/not-present "$@"
    fi
}

run "$out/seed3" "$here/link_seed.burhan" "$out/link-again"
cmp "$out/third/link-seed" "$out/link-again"
run "$out/seed3" "$out/third/core.burhan" "$out/core-again"
run "$out/core-again" < "$here/runtime.burhan" > "$out/runtime-again.hex"
cmp "$out/third/runtime.hex" "$out/runtime-again.hex"
sha256sum "$here/seed1" "$out/seed2" "$out/seed3"
