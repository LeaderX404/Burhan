#!/bin/sh
# Active test gate: native Burhan seeds, emulators, hosts and real BIOS.
# The Rust reference is available in the historical checkout (see docs).
set -eu
cd "$(dirname "$0")"
sh scripts/stdlib_release.sh --verify
sh verify_sovereign.sh
node --test tests/x86_emulator.test.mjs
node --test tests/bios_apps.test.mjs
node --test tests/wasm_backend.test.mjs tests/riscv_backend.test.mjs tests/riscv_emulator.test.mjs tests/riscv_accel.test.mjs
# This historical RV32I C-template backend is not the sovereign RV32IMFD
# path; run its remaining reference tests separately when tools are present.
if [ "${BURHAN_LEGACY_RV32:-0}" = 1 ]; then
    node --test tests/riscv_apps.test.mjs
else
    echo "Legacy RV32I C-template tests are not in the sovereign gate; set BURHAN_LEGACY_RV32=1 for the reference suite."
fi
