#!/usr/bin/env sh
#
# Local usage (Linux/macOS/WSL, with Rust installed):
#   sh run_tests.sh
# Or make it executable once, then run:
#   chmod +x run_tests.sh
#   ./run_tests.sh
#
# Android usage (Termux):
#   pkg update
#   pkg install rust
#   cd ~/Burhan
#   sh run_tests.sh
#
# Docker fallback (when cargo is not installed):
#   Install Docker, then run "sh run_tests.sh".
#   The script builds the local Dockerfile and runs the same Cargo commands.
#
# This script does not use GitHub Actions.

set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
cd "$SCRIPT_DIR"

run_cargo_checks() {
    cargo test --all-targets
    cargo run
    cargo run -- asm
}

if command -v cargo >/dev/null 2>&1; then
    echo "Rust toolchain found. Running local tests and demos..."
    run_cargo_checks
elif command -v docker >/dev/null 2>&1; then
    echo "Cargo not found. Using the repository Dockerfile..."
    docker build -t burhan-rust .
    docker run --rm burhan-rust cargo test --all-targets
    docker run --rm burhan-rust cargo run
    docker run --rm burhan-rust cargo run -- asm
else
    echo "No Rust/Cargo or Docker installation was found." >&2
    echo "Install Rust, then run: sh run_tests.sh" >&2
    echo "On Android Termux: pkg install rust" >&2
    exit 127
fi
