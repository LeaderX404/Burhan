#!/usr/bin/env sh
# Build compiler.img through the dedicated Burhan Stage-0 binary.

set -eu

ROOT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
cd "$ROOT_DIR"

command -v cargo >/dev/null 2>&1 || {
    printf '%s\n' "[Burhan] Cargo is required to run the Rust stage-0 compiler." >&2
    exit 1
}

printf '%s\n' "[Burhan] Building compiler.img from compiler.burhan..."
cargo run --bin burhan_bootstrap

[ -s compiler.img ] || {
    printf '%s\n' "[Burhan] ERROR: compiler.img was not created or is empty." >&2
    exit 1
}

IMAGE_SIZE="$(wc -c < compiler.img | tr -d ' ')"
printf '%s\n' "[Burhan] Created compiler.img (${IMAGE_SIZE} bytes)."
