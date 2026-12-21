#!/bin/sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
[ "$#" = 1 ] || { echo "Usage: sh x86/emulator/build.sh NEW_DIRECTORY" >&2; exit 2; }
mkdir "$1"
out=$(CDPATH= cd -- "$1" && pwd)
target=i386
seed="$root/seed1"
if [ "${BURHAN_TEST_X64:-0}" = 1 ]; then
    [ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] || exit 1
    target=x64
    seed="$root/linux/x86_64/seed1"
    run() { PATH=/not-present "$@"; }
elif [ "${BURHAN_NATIVE_I386:-0}" = 1 ]; then
    run() { "$@"; }
else
    runner=$(command -v "${QEMU_I386:-qemu-i386}") || { echo "QEMU i386 required" >&2; exit 1; }
    run() { "$runner" "$@"; }
fi
src="$root/x86/emulator"
run "$seed" "$src/link.burhan" "$out/link"
run "$out/link" "$root" "$target" > "$out/core.burhan"
run "$seed" "$out/core.burhan" "$out/core"
cat "$src/machine.burhan" "$src/devices.burhan" "$src/brh1.burhan" > "$out/emulator.burhan"
if [ "$target" = x64 ]; then
    cat "$src/system_x64.burhan" >> "$out/emulator.burhan"
fi
cat "$src/host.burhan" >> "$out/emulator.burhan"
run "$out/core" < "$out/emulator.burhan" > "$out/emulator.hex"
if [ "$target" = x64 ]; then
    run "$seed" "$root/x86/link.burhan" "$out/link-source"
    run "$out/link-source" "$root" > "$out/link-elf.burhan"
    run "$seed" "$out/link-elf.burhan" "$out/link-elf"
    run "$out/link-elf" "$out/emulator.hex" "$out/x86emu"
else
    run "$seed" "$src/wrap.burhan" "$out/wrap"
    run "$out/wrap" "$out/x86emu" < "$out/emulator.hex"
fi
