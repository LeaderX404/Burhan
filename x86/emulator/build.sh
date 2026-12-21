#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
[ "$#" = 1 ] || { echo "Usage: sh x86/emulator/build.sh NEW_DIRECTORY" >&2; exit 2; }
mkdir "$1"
out=$(CDPATH= cd -- "$1" && pwd)
if [ "${BURHAN_NATIVE_I386:-0}" = 1 ]; then
    run() { "$@"; }
else
    runner=$(command -v "${QEMU_I386:-qemu-i386}") || { echo "QEMU i386 required" >&2; exit 1; }
    run() { "$runner" "$@"; }
fi
src="$root/x86/emulator"
run "$root/seed1" "$src/link.burhan" "$out/link"
run "$out/link" "$root" > "$out/core.burhan"
run "$root/seed1" "$out/core.burhan" "$out/core"
run "$root/seed1" "$src/wrap.burhan" "$out/wrap"
cat "$src/machine.burhan" "$src/devices.burhan" "$src/host.burhan" > "$out/emulator.burhan"
run "$out/core" < "$out/emulator.burhan" > "$out/emulator.hex"
run "$out/wrap" "$out/x86emu" < "$out/emulator.hex"
