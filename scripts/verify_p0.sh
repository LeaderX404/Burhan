#!/bin/sh
# Local P0 gate (no GitHub Actions dependency). Cross-emission is not ARM64 execution.
set -eu
cd "$(dirname "$0")/.."
[ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] || {
    echo 'Native Linux x86-64 required for P0 host qualification' >&2; exit 1;
}
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT HUP INT TERM
env -i PATH=/not-present ./tools/burhan verify-x64 "$out/native-x64"
sh wasm/sovereign/verify.sh
sh linux/x86_64/rebuild.sh wasm/sovereign/seed1.wasm "$out/cross"
cmp linux/x86_64/seed1 "$out/cross/seed"
BURHAN_TEST_X64=1 node --test tests/linux_runtime.test.mjs tests/linux_package.test.mjs
./tools/burhan verify-network "$out/network"
./tools/burhan verify-tls "$out/tls"
node --test tests/tls_native.test.mjs tests/dns_native.test.mjs tests/wasm_isolation.test.mjs tests/snapshot_native.test.mjs tests/approvals_native.test.mjs
./tools/burhan verify-files "$out/files"
./tools/burhan verify-elf "$out/elf"
./tools/burhan verify-stage1-service "$out/service57"
./tools/burhan verify-arm64-cross "$out/arm64-cross"
./tools/burhan verify-bios-cross "$out/bios-cross"
./tools/burhan verify-apps
node --test tests/wasm_backend.test.mjs tests/wasm_sovereign.test.mjs
echo 'P0 host gates passed. ARM64 execution and BIOS boot still require dedicated runner gates.'
