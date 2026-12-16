#!/usr/bin/env sh
#
# Build and verify the ATA PIO hard-disk image.
#
# Local usage:
#   sh run_tests.sh
#
# On Linux x86_64 with QEMU installed, launch the generated image manually:
#   qemu-system-i386 -drive format=raw,file=burhan.img,if=ide,index=0 -boot c

set -eu

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR"

run_cargo_checks() {
    cargo run --quiet --bin burhan_bootstrap -- --rebuild-seed
    cargo run --quiet --bin burhan_bootstrap -- --run-stage1 examples/stage1_variable.burhan
    cargo test --all-targets --features unit-tests
    cargo run --quiet
    cargo run --quiet -- asm
    cargo run --quiet -- build
}

if command -v cargo >/dev/null 2>&1; then
    echo "Rust toolchain found. Running tests and building the ATA PIO image..."
    run_cargo_checks
elif command -v docker >/dev/null 2>&1; then
    echo "Cargo not found. Using the repository Dockerfile..."
    docker build -t burhan-rust .
    docker run --rm --entrypoint cargo -v "$SCRIPT_DIR:/workspace" burhan-rust run --quiet --bin burhan_bootstrap -- --rebuild-seed
    docker run --rm --entrypoint cargo -v "$SCRIPT_DIR:/workspace" burhan-rust run --quiet --bin burhan_bootstrap -- --run-stage1 examples/stage1_variable.burhan
    docker run --rm --entrypoint cargo -v "$SCRIPT_DIR:/workspace" burhan-rust test --all-targets --features unit-tests
    docker run --rm --entrypoint cargo -v "$SCRIPT_DIR:/workspace" burhan-rust run --quiet -- build
else
    echo "No Rust/Cargo or Docker installation was found." >&2
    echo "Install Rust, then run: sh run_tests.sh" >&2
    exit 127
fi

if [ ! -f burhan.img ]; then
    echo "burhan.img was not created." >&2
    exit 1
fi

image_size="$(wc -c < burhan.img | tr -d ' ')"
if [ "$image_size" != "10485760" ]; then
    echo "Unexpected ATA disk image size: $image_size" >&2
    exit 1
fi

signature="$(od -An -tx1 -j510 -N2 burhan.img | tr -d ' \n')"
if [ "$signature" != "55aa" ]; then
    echo "Invalid BIOS boot signature: $signature" >&2
    exit 1
fi

echo "ATA disk image checks passed: 10 MiB and boot signature 55 AA."

if command -v qemu-system-i386 >/dev/null 2>&1; then
    echo "QEMU is installed. Launch with:"
    echo "qemu-system-i386 -drive format=raw,file=burhan.img,if=ide,index=0 -boot c"
else
    echo "QEMU is not installed; emulator execution was not attempted."
fi
