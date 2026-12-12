#!/usr/bin/env sh
# Build the Burhan self-hosting compiler payload with the Rust stage-0 compiler.

set -eu

ROOT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
cd "$ROOT_DIR"

command -v cargo >/dev/null 2>&1 || {
    printf '%s\n' "[Burhan] Cargo is required to run the Rust stage-0 compiler." >&2
    exit 1
}

printf '%s\n' "[Burhan] Compiling compiler.burhan with the Rust stage-0 compiler..."
cargo run --quiet --bin burhan-bootstrap -- compiler.burhan compiler.img

[ -s compiler.img ] || {
    printf '%s\n' "[Burhan] ERROR: compiler.img was not created or is empty." >&2
    exit 1
}

IMAGE_SIZE="$(wc -c < compiler.img | tr -d ' ')"
printf '%s\n' "[Burhan] Created compiler.img (${IMAGE_SIZE} bytes)."
printf '%s\n' "[Burhan] Output is a flat x86 payload, not a bootable BIOS disk image."
