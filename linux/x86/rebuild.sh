#!/bin/sh
# Build from an executable Burhan compiler, including the runtime and ELF entry.
set -eu
if [ "$#" -ne 2 ]; then
    echo 'Usage: sh linux/x86/rebuild.sh SEED NEW_DIRECTORY' >&2
    exit 2
fi
here=$(CDPATH='' cd -P "$(dirname "$0")" && pwd)
root=$(CDPATH='' cd -P "$here/../.." && pwd)
seed=$1
mkdir -- "$2"
out=$(CDPATH='' cd -P -- "$2" && pwd)
runner=
if [ -n "${QEMU_I386:-}" ]; then
    runner=$(command -v "$QEMU_I386") || { echo "Missing QEMU_I386: $QEMU_I386" >&2; exit 1; }
elif [ "${BURHAN_NATIVE_I386:-0}" != 1 ]; then
    runner=$(command -v qemu-i386 || command -v qemu-i386-static) || {
        echo 'Install qemu-i386 or set BURHAN_NATIVE_I386=1 on a compatible kernel.' >&2
        exit 1
    }
fi
case "$runner" in
    /*|"") ;;
    *) runner="$PWD/$runner" ;;
esac
run() {
    if [ -n "$runner" ]; then
        PATH=/not-present "$runner" "$@"
    else
        PATH=/not-present "$@"
    fi
}

run "$seed" "$here/link_core.burhan" "$out/link-core"
run "$out/link-core" "$root" > "$out/core.burhan"
run "$seed" "$out/core.burhan" "$out/core"
run "$out/core" < "$here/runtime.burhan" > "$out/runtime.hex"
run "$seed" "$here/link_seed.burhan" "$out/link-seed"
run "$out/link-seed" "$root" --bootstrap > "$out/bootstrap.burhan"
run "$out/link-seed" "$root" "$out/runtime.hex" > "$out/compiler.burhan"
run "$seed" "$out/bootstrap.burhan" "$out/bootstrap"
# This intermediate compiler reads runtime.hex in the build directory.
(cd "$out" && run ./bootstrap compiler.burhan seed)
