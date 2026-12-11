#!/usr/bin/env sh
#
# Local usage (Linux/macOS/WSL, with Rust installed):
#   sh run_tests.sh
# Or:
#   chmod +x run_tests.sh && ./run_tests.sh
#
# Android usage (Termux):
#   pkg update
#   pkg install rust
#   cd /path/to/Burhan
#   sh run_tests.sh
#
# Docker fallback when Cargo is unavailable:
#   sh run_tests.sh
# The Docker path mounts the project folder so program.elf remains in this folder.
#
# On Linux x86_64, the generated interactive ELF receives sample stdin and is checked.
# On other host architectures, only the build/tests are run.
# This script does not use GitHub Actions.

set -eu

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR"

run_cargo_checks() {
    cargo test --all-targets
    cargo run
    cargo run -- asm
    cargo run -- build
}

if command -v cargo >/dev/null 2>&1; then
    echo "Rust toolchain found. Running local tests and demos..."
    run_cargo_checks
elif command -v docker >/dev/null 2>&1; then
    echo "Cargo not found. Using the repository Dockerfile..."
    docker build -t burhan-rust .
    docker run --rm -v "$SCRIPT_DIR:/workspace" burhan-rust cargo test --all-targets
    docker run --rm -v "$SCRIPT_DIR:/workspace" burhan-rust cargo run
    docker run --rm -v "$SCRIPT_DIR:/workspace" burhan-rust cargo run -- asm
    docker run --rm -v "$SCRIPT_DIR:/workspace" burhan-rust cargo run -- build
else
    echo "No Rust/Cargo or Docker installation was found." >&2
    echo "Install Rust, then run: sh run_tests.sh" >&2
    echo "On Android Termux: pkg install rust" >&2
    exit 127
fi

if [ "$(uname -s)" = "Linux" ] && [ "$(uname -m)" = "x86_64" ]; then
    echo "Executing generated ELF on Linux x86_64..."
    actual_output="$(printf 'أحمد\n' | ./program.elf)"
    expected_output="ما هو اسمك؟مرحباً بك يا أحمد"

    if [ "$actual_output" != "$expected_output" ]; then
        echo "Unexpected interactive program output." >&2
        printf 'Expected: %s\nActual:   %s\n' "$expected_output" "$actual_output" >&2
        exit 1
    fi

    echo "Interactive execution passed: stdin was read and the name was printed."
else
    echo "Skipping native ELF execution: this host is not Linux x86_64."
fi
