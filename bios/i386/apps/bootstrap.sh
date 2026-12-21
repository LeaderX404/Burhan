#!/bin/sh
# One-time cross-bootstrap from Burhan's Linux/i386 seed. No language toolchain.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../../.." && pwd)
if [ "$#" != 1 ]; then
    echo "Usage: sh bios/i386/apps/bootstrap.sh NEW_DIRECTORY" >&2
    exit 2
fi
mkdir "$1"
dir=$(CDPATH= cd -- "$1" && pwd)
if [ "${BURHAN_NATIVE_I386:-0}" = 1 ]; then
    run() { "$@"; }
else
    run() { "${QEMU_I386:-qemu-i386}" "$@"; }
fi
src="$root/bios/i386/apps"
seed="$root/seed1"
run "$seed" "$src/link.burhan" "$dir/link"
run "$seed" "$src/build.burhan" "$dir/build"
run "$seed" "$src/package_file.burhan" "$dir/package_file"
for mode in core runtime compiler package; do
    run "$dir/link" "$root" "$mode" > "$dir/$mode.burhan"
done
run "$seed" "$dir/core.burhan" "$dir/core"
run "$seed" "$dir/compiler.burhan" "$dir/cross"
run "$dir/core" < "$dir/runtime.burhan" > "$dir/runtime.hex"
run "$dir/cross" < "$dir/compiler.burhan" > "$dir/seed1.hex"
