#!/bin/sh
# Build the deliberately minimal BIOS real-mode Hello World disk image.

set -eu

ROOT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
cd "$ROOT_DIR"
mkdir -p build

printf '\n[Burhan] Running Rust tests...\n'
cargo test --all-targets --features unit-tests

printf '\n[Burhan] Building the minimal BIOS Hello World image...\n'
cargo run --quiet -- build -f examples/hello.burhan -o build/hello.img

printf '\n[Burhan] Image created: build/hello.img\n'
printf '[Burhan] Boot path: BIOS INT 13h → real mode → VGA text memory 0xB8000.\n'
printf '[Burhan] The kernel writes one A character and halts.\n'

if command -v qemu-system-i386 >/dev/null 2>&1; then
    printf '\n[Burhan] Run it with QEMU:\n'
    printf '  qemu-system-i386 -drive format=raw,file=build/hello.img,if=ide,index=0 -boot c\n'
else
    printf '\n[Burhan] QEMU is not installed; the raw image is ready for a QEMU host or IDE disk.\n'
fi

printf '\n[Burhan] Minimal BIOS bootstrap image generation complete.\n'
