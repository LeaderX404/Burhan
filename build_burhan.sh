#!/bin/sh
# Stage-0 bootstrap: the Rust compiler builds native 32-bit Burhan disk images.
# compiler.img runs the current lexer seed; full self-hosting is a later stage.

set -eu

ROOT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
cd "$ROOT_DIR"
mkdir -p build

printf '\n[Burhan] Running compiler tests...\n'
cargo test --all-targets --features unit-tests

printf '\n[Burhan] Compiling the Burhan lexer seed to a bootable image...\n'
cargo run --quiet -- build -f compiler.burhan -o build/compiler.img

printf '\n[Burhan] Compiling the first multi-function program to a bootable image...\n'
cargo run --quiet -- build -f examples/hello.burhan -o build/hello.img

printf '\n[Burhan] Bare-Metal images created:\n'
printf '  build/compiler.img\n'
printf '  build/hello.img\n'
printf '[Burhan] The development boot PIN is embedded in the boot sector.\n'

if command -v qemu-system-i386 >/dev/null 2>&1; then
    printf '\n[Burhan] QEMU is available. Run either image with:\n'
    printf '  qemu-system-i386 -drive format=raw,file=build/hello.img\n'
else
    printf '\n[Burhan] QEMU is not installed; the raw images are ready for a QEMU host or IDE disk.\n'
fi

printf '\n[Burhan] Stage-0 Bare-Metal bootstrap image generation complete.\n'
printf '[Burhan] Full Rust independence still requires runtime source input, token storage, iteration, and Burhan-native code generation.\n'
