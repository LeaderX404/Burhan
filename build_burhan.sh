#!/bin/sh
# Stage-0 bootstrap using Rust to translate Burhan sources into bare-metal disk images.
# This demonstrates the first bootstrap stage; it does not yet remove Rust from the toolchain.

set -eu

ROOT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
cd "$ROOT_DIR"
mkdir -p build

printf '\n[Burhan] Running compiler tests...\n'
cargo test --all-targets --features unit-tests

printf '\n[Burhan] Building the Burhan lexer seed as a bare-metal image...\n'
cargo run --quiet -- build -f compiler.burhan -o build/compiler.img

printf '\n[Burhan] Building the first multi-function example as a bare-metal image...\n'
cargo run --quiet -- build -f examples/hello.burhan -o build/hello.img

printf '\n[Burhan] Images are ready for QEMU or a physical IDE-compatible target.\n'
printf '[Burhan] Example: qemu-system-i386 -drive format=raw,file=build/hello.img\n'
printf '[Burhan] The development boot PIN is embedded in the boot sector.\n'
printf '[Burhan] Stage-0 remains Rust-hosted; self-hosting needs Burhan runtime input, token storage,\n'
printf '[Burhan] iteration, and native code generation implemented in Burhan itself.\n'
