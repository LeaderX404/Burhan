#!/bin/sh
# Rebuild the whole RV32I compiler and runtime using a native Burhan seed.
set -eu
if [ "$#" -ne 2 ]; then
    echo 'Usage: sh riscv/rv32i/rebuild.sh SEED NEW_DIRECTORY' >&2
    exit 2
fi
here=$(CDPATH='' cd -P "$(dirname "$0")" && pwd)
root=$(CDPATH='' cd -P "$here/../.." && pwd)
seed=$(realpath "$1")
mkdir -- "$2"
out=$(CDPATH='' cd -P -- "$2" && pwd)
runner=
if [ -n "${QEMU_RISCV32:-}" ]; then
    runner=$(command -v "$QEMU_RISCV32")
elif [ "${BURHAN_NATIVE_RV32:-0}" != 1 ]; then
    runner=$(command -v qemu-riscv32 || command -v qemu-riscv32-static) || {
        echo 'Install qemu-riscv32 or set BURHAN_NATIVE_RV32=1 on a compatible kernel.' >&2
        exit 1
    }
fi
case "$runner" in
    /*|"") ;;
    *) runner="$PWD/$runner" ;;
esac
run() {
    if [ -n "$runner" ]; then
        PATH=/not-present "$runner" -cpu rv32i "$@"
    else
        PATH=/not-present "$@"
    fi
}
run "$seed" "$here/link_core.burhan" "$out/link-core"
run "$out/link-core" "$root" > "$out/core.burhan"
run "$seed" "$out/core.burhan" "$out/core"
run "$seed" "$here/link_runtime.burhan" "$out/link-runtime"
run "$out/link-runtime" "$root" > "$out/runtime.burhan"
run "$out/core" < "$out/runtime.burhan" > "$out/runtime.hex"
run "$seed" "$here/link_seed.burhan" "$out/link-seed"
run "$out/link-seed" "$root" --bootstrap > "$out/bootstrap.burhan"
run "$out/link-seed" "$root" "$out/runtime.hex" > "$out/compiler.burhan"
run "$seed" "$out/bootstrap.burhan" "$out/bootstrap"
(cd "$out" && run ./bootstrap compiler.burhan seed)
