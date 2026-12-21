#!/bin/sh
# The migrated Stage-1 gate is mandatory on supported hosts. No Cargo fallback.
set -eu
cd "$(dirname "$0")/.."
[ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] || {
    echo 'P1 native guest/BIOS-builder qualification requires Linux x86-64.' >&2
    exit 1
}
command -v node >/dev/null
node --test tests/x86_guest.test.mjs
BURHAN_TEST_X64=1 node --test tests/x86_emulator.test.mjs
# Keep the already-existing RV32I implementation and its verification.
node --test tests/riscv_backend.test.mjs tests/riscv_emulator.test.mjs tests/riscv_accel.test.mjs tests/riscv_apps.test.mjs tests/logic_sovereign.test.mjs
echo 'P1 guest CPU and virtual-device tests passed; independent BIOS qualification requires QEMU system.'
