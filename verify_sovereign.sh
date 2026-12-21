#!/bin/sh
# Independent compiler paths only. Rust/C/GCC are not used by this suite.
set -eu
cd "$(dirname "$0")"
# P8: explicit target gate. Cross-build ARM64 only once, then execute it
# and both successor generations on ARM64. Do not count skipped TAP tests.
if [ "${1:-}" = --p8 ]; then
    [ "$#" -eq 1 ] || exit 2
    [ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] || {
        echo 'P8 cross-host requires Linux x86-64' >&2; exit 1;
    }
    unset BURHAN_TEST_X64 BURHAN_TEST_ARM64 BURHAN_TEST_WASM BURHAN_TEST_RV32 BURHAN_TEST_RV32I BURHAN_TEST_SEED
    unset BURHAN_NATIVE_RV32 BURHAN_NATIVE_I386
    QEMU_SYSTEM_I386=$(command -v "${QEMU_SYSTEM_I386:-qemu-system-i386}") || exit 1
    QEMU_RISCV32=$(command -v "${QEMU_RISCV32:-qemu-riscv32}") || exit 1
    QEMU_AARCH64=$(command -v "${QEMU_AARCH64:-qemu-aarch64}") || exit 1
    export QEMU_SYSTEM_I386 QEMU_RISCV32 QEMU_AARCH64
    out=$(mktemp -d)
    trap 'rm -rf "$out"' EXIT HUP INT TERM
    checked_tap() {
        # Explicit exit check as POSIX sh has no pipefail.
        if "$@" > "$out/tap.log" 2>&1; then
            cat "$out/tap.log"
        else
            cat "$out/tap.log" >&2
            return 1
        fi
        grep -Eq '^# skipped 0$' "$out/tap.log" || {
            echo 'Missing zero-skip TAP summary' >&2; return 1;
        }
        if grep -Eq '^# (skipped|cancelled|todo) [1-9][0-9]*$|^ok .*# (SKIP|TODO)' "$out/tap.log"; then
            echo 'P8 requires executed tests, without skips or TODOs' >&2; return 1
        fi
    }
    BURHAN_TEST_X64=1 checked_tap node --test --test-reporter=tap tests/bios_sovereign.test.mjs tests/bios_apps.test.mjs
    ./tools/burhan verify-bios-cross "$out/bios-cross"
    sh riscv/rv32/verify.sh
    BURHAN_TEST_RV32=1 checked_tap node --test --test-reporter=tap tests/linux_runtime.test.mjs tests/riscv_sovereign.test.mjs
    sh riscv/rv32i/verify.sh
    BURHAN_TEST_RV32I=1 checked_tap node --test --test-reporter=tap tests/linux_runtime.test.mjs tests/riscv_sovereign.test.mjs tests/riscv_apps.test.mjs
    (unset QEMU_AARCH64; sh linux/arm64/rebuild.sh linux/x86_64/seed1 "$out/arm64-g1")
    NODE_OPTIONS=--test-reporter=tap checked_tap sh linux/arm64/verify.sh "$out/arm64-g1/seed"
    echo 'P8 BIOS, RV32IMFD, RV32I and ARM64 target gate passed.'
    exit 0
fi
[ "$#" -eq 0 ] || { echo 'Usage: sh verify_sovereign.sh [--p8]' >&2; exit 2; }
if [ "${BURHAN_NATIVE_I386:-0}" != 1 ]; then
    command -v "${QEMU_I386:-qemu-i386}" >/dev/null
fi
if [ "${BURHAN_NATIVE_RV32:-0}" != 1 ]; then
    command -v "${QEMU_RISCV32:-qemu-riscv32}" >/dev/null
fi
command -v "${QEMU_SYSTEM_I386:-qemu-system-i386}" >/dev/null
sh linux/x86/verify.sh
sh riscv/rv32/verify.sh
sh riscv/rv32i/verify.sh
sh wasm/sovereign/verify.sh
node --test tests/linux_runtime.test.mjs tests/linux_seed.test.mjs tests/linux_apps.test.mjs tests/linux_x86.test.mjs
BURHAN_TEST_RV32=1 node --test tests/linux_runtime.test.mjs
BURHAN_TEST_RV32I=1 node --test tests/linux_runtime.test.mjs tests/riscv_sovereign.test.mjs
BURHAN_TEST_WASM=1 node --test tests/linux_runtime.test.mjs
node --test tests/riscv_sovereign.test.mjs tests/wasm_sovereign.test.mjs tests/bios_sovereign.test.mjs
node --test tests/logic_sovereign.test.mjs tests/riscv_apps.test.mjs
