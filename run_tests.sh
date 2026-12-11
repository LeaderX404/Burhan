#!/usr/bin/env sh
#
# Local usage (Linux/macOS/WSL, with Rust installed):
#   sh run_tests.sh
# Or make it executable once, then run:
#   chmod +x run_tests.sh
#   ./run_tests.sh
#
# Android usage (Termux; run these commands inside the repository folder):
#   pkg update
#   pkg install rust
#   cd /path/to/Burhan
#   sh run_tests.sh
#
# Docker fallback (desktop systems with Docker installed, when cargo is absent):
#   sh run_tests.sh
#   The script builds the local Dockerfile, then runs Cargo tests and demos.
#
# This script does not use GitHub Actions.

set -eu

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR"

run_cargo_checks() {
    cargo test --all-targets
    cargo run
    cargo run -- asm
    cargo run -- build "احمل 5 في المسجل_الأول"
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
    docker run --rm -v "$SCRIPT_DIR:/workspace" burhan-rust cargo run -- build "احمل 5 في المسجل_الأول"
else
    echo "No Rust/Cargo or Docker installation was found." >&2
    echo "Install Rust, then run: sh run_tests.sh" >&2
    echo "On Android Termux: pkg install rust" >&2
    exit 127
fi
