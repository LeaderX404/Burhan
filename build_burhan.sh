#!/bin/sh
# Stage-0 bootstrap: Rust compiles Burhan source into hosted x86-64 ELF programs.
# This is not full self-hosting yet; compiler.elf demonstrates the Burhan lexer
# directive, but it cannot compile another source file on its own.

set -eu

ROOT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
cd "$ROOT_DIR"
mkdir -p build

printf '\n[Burhan] Running compiler tests...\n'
cargo test --all-targets --features unit-tests

printf '\n[Burhan] Compiling the Burhan lexer seed...\n'
cargo run --quiet -- build -f compiler.burhan -o build/compiler.elf

printf '\n[Burhan] Compiling the first multi-function program...\n'
cargo run --quiet -- build -f examples/hello.burhan -o build/hello.elf

case "$(uname -s)-$(uname -m)" in
    Linux-x86_64)
        printf '\n[Burhan] Running compiler.elf (lexer demonstration)...\n'
        ./build/compiler.elf
        printf '\n[Burhan] Running hello.elf...\n'
        ./build/hello.elf
        ;;
    *)
        printf '\n[Burhan] ELF files built. Execution is skipped on this host; target is Linux x86-64.\n'
        ;;
esac

printf '\n[Burhan] Stage-0 bootstrap complete.\n'
printf '[Burhan] Full Rust independence still requires runtime string input, iteration, token storage, and self-hosted code generation.\n'
