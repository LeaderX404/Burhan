#!/bin/sh
# Build the real Stage-1 BIOS disk with Burhan, no legacy host toolchain.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
[ "$#" -ge 2 ] && [ "$#" -le 3 ] || { echo "Usage: sh scripts/stage1_image.sh SOURCE OUTPUT [--compile|--run|--vga]" >&2; exit 2; }
src=$1
out=$2
mode=${3:---vga}
case "$mode" in --compile|--run|--vga) ;; *) exit 2;; esac
if [ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] && [ "${BURHAN_NATIVE_I386:-0}" != 1 ]; then
    exec "$root/tools/burhan" bios-image "$src" "$out" "$mode"
fi
[ ! -e "$out" ] || { echo "Refusing to overwrite $out" >&2; exit 1; }
seed_host="$root/seed1"
if [ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] && [ "${BURHAN_NATIVE_I386:-0}" != 1 ]; then
    export BURHAN_TEST_X64=1
    seed_host="$root/linux/x86_64/seed1"
    run() { PATH=/not-present "$@"; }
elif [ "${BURHAN_NATIVE_I386:-0}" = 1 ]; then
    run() { "$@"; }
else
    runner=$(command -v "${QEMU_I386:-qemu-i386}") || { echo "QEMU i386 required" >&2; exit 1; }
    run() { "$runner" "$@"; }
fi
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
sh "$root/x86/emulator/build.sh" "$dir/emulator"
seed="$root/src/bin/bootstrap_compiler.bin"
# Validate BRH1 and the emitted stream, not merely the existence of the file.
run "$dir/emulator/x86emu" check "$seed" "$src"
run "$seed_host" "$root/bios/i386/build.burhan" "$dir/build"
od -An -v -tx1 "$seed" | tr -d ' \n' > "$dir/seed.hex"
case "$mode" in
    --vga)
        cat "$root/bios/i386/font.burhan" "$root/bios/i386/vga.burhan" | run "$dir/emulator/core" > "$dir/font.hex"
        run "$dir/build" "$dir/seed.hex" "$src" "$out" --vga "$dir/font.hex"
        ;;
    --run) run "$dir/build" "$dir/seed.hex" "$src" "$out" --run ;;
    --compile) run "$dir/build" "$dir/seed.hex" "$src" "$out" ;;
esac
# The sovereign BIOS builder writes a 1 MiB boot disk. Expand the unused
# tail to the original 10 MiB geometry; no boot or compiler bytes change.
[ "$(wc -c < "$out" | tr -d ' ')" = 1048576 ]
truncate -s 10485760 "$out"
[ "$(wc -c < "$out" | tr -d ' ')" = 10485760 ]
[ "$(od -An -tx1 -j510 -N2 "$out" | tr -d ' \n')" = 55aa ]
printf 'Burhan BIOS image: %s (10 MiB, signature 55aa)\n' "$out"
