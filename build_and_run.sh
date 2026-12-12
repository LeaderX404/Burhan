#!/bin/sh
#
# Install prerequisites, test Burhan, build the BIOS real-mode Hello World image, and launch QEMU.
#
# Native Linux/macOS:
#   sh build_and_run.sh
#
# Build and test without launching QEMU:
#   BURHAN_BUILD_ONLY=1 sh build_and_run.sh
#
# Headless QEMU with VNC on TCP 5901:
#   BURHAN_QEMU_HEADLESS=1 sh build_and_run.sh
#

set -eu

ROOT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
cd "$ROOT_DIR"

log() {
    printf '\n[Burhan] %s\n' "$*"
}

fail() {
    printf '\n[Burhan] ERROR: %s\n' "$*" >&2
    exit 1
}

install_linux_packages() {
    if ! command -v apt-get >/dev/null 2>&1; then
        fail "Linux detected, but apt-get is unavailable. Install Rust and QEMU manually."
    fi

    if [ "$(id -u)" -eq 0 ]; then
        APT="apt-get"
    elif command -v sudo >/dev/null 2>&1; then
        APT="sudo apt-get"
    else
        fail "apt-get needs root privileges. Install prerequisites or rerun with sudo."
    fi

    log "Installing build tools and QEMU with apt..."
    $APT update
    $APT install -y ca-certificates curl build-essential qemu-system-x86 qemu-utils

    if ! command -v cargo >/dev/null 2>&1; then
        log "Installing the stable Rust toolchain with rustup..."
        curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable
        if [ -f "$HOME/.cargo/env" ]; then
            . "$HOME/.cargo/env"
        fi
        PATH="$HOME/.cargo/bin:$PATH"
        export PATH
    fi
}

install_macos_packages() {
    if ! command -v brew >/dev/null 2>&1; then
        fail "macOS detected, but Homebrew is unavailable. Install Homebrew, Rust, and QEMU first."
    fi

    if ! command -v cargo >/dev/null 2>&1; then
        log "Installing Rust with Homebrew..."
        brew install rust
    fi
    if ! command -v qemu-system-i386 >/dev/null 2>&1; then
        log "Installing QEMU with Homebrew..."
        brew install qemu
    fi
}

ensure_prerequisites() {
    OS_NAME="$(uname -s)"
    if command -v cargo >/dev/null 2>&1 && command -v qemu-system-i386 >/dev/null 2>&1; then
        return
    fi

    case "$OS_NAME" in
        Linux) install_linux_packages ;;
        Darwin) install_macos_packages ;;
        *) fail "Unsupported operating system: $OS_NAME. Supported installers: apt and Homebrew." ;;
    esac

    if [ -f "$HOME/.cargo/env" ]; then
        . "$HOME/.cargo/env"
    fi
    PATH="$HOME/.cargo/bin:$PATH"
    export PATH

    command -v cargo >/dev/null 2>&1 || fail "Cargo is still unavailable after installation."
    command -v qemu-system-i386 >/dev/null 2>&1 || fail "qemu-system-i386 is still unavailable after installation."
}

ensure_prerequisites

log "Running Rust checks and unit tests..."
cargo check --all-targets
cargo test --all-targets --features unit-tests

log "Building the minimal BIOS Hello World image..."
cargo run --quiet -- build

[ -f burhan.img ] || fail "The build did not create burhan.img."

IMAGE_SIZE="$(wc -c < burhan.img | tr -d ' ')"
[ "$IMAGE_SIZE" = "10485760" ] || fail "Expected a 10 MiB image; found $IMAGE_SIZE bytes."

BOOT_SIGNATURE="$(od -An -tx1 -j510 -N2 burhan.img | tr -d ' \n')"
[ "$BOOT_SIGNATURE" = "55aa" ] || fail "Invalid BIOS boot signature: $BOOT_SIGNATURE."

log "Image verification passed: 10 MiB, boot signature 55 AA."
log "Boot image: $ROOT_DIR/burhan.img"

if [ "${BURHAN_BUILD_ONLY:-0}" = "1" ]; then
    log "BURHAN_BUILD_ONLY=1; QEMU launch skipped."
    exit 0
fi

if [ "${BURHAN_QEMU_HEADLESS:-0}" = "1" ]; then
    VNC_BIND="${BURHAN_QEMU_VNC_HOST:-127.0.0.1}"
    log "Starting QEMU without a local window; connect a VNC client to localhost:5901."
    exec qemu-system-i386 \
        -drive format=raw,file=burhan.img,if=ide,index=0 \
        -boot c -m 64M -no-reboot -no-shutdown \
        -display none -vnc "${VNC_BIND}:1"
fi

log "Starting the Burhan IDE image in QEMU..."
exec qemu-system-i386 \
    -drive format=raw,file=burhan.img,if=ide,index=0 \
    -boot c -m 64M -no-reboot -no-shutdown
