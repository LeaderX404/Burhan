#!/bin/sh
# Independent compiler paths only. Rust/C/GCC are not used by this suite.
set -eu
cd "$(dirname "$0")"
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
