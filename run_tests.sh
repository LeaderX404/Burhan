#!/usr/bin/env sh
#
# Test Burhan and prove fresh x86, WebAssembly, and RISC-V generations agree.
# Run with: sh run_tests.sh

set -eu

SCRIPT_DIR="$(CDPATH= cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR"

fail() {
    printf '%s\n' "$*" >&2
    exit 1
}

if ! command -v cargo >/dev/null 2>&1; then
    command -v docker >/dev/null 2>&1 ||
        fail "Cargo or Docker is required. Install Rust, Node.js, and qemu-riscv32, then run: sh run_tests.sh"
    echo "Cargo not found. Building the Docker test image with Node and RISC-V QEMU..."
    docker build -t burhan-rust .
    docker build -t burhan-test-all - <<'DOCKERFILE'
FROM burhan-rust
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        nodejs qemu-user python3 gcc-riscv64-unknown-elf binutils-riscv64-unknown-elf \
    && rm -rf /var/lib/apt/lists/*
DOCKERFILE
    # The whole test runs in one container; its temporary seeds stay there.
    # A host QEMU_RISCV32 path is not assumed to exist in the container.
    exec docker run --rm --entrypoint sh -v "$SCRIPT_DIR:/workspace" -w /workspace \
        burhan-test-all ./run_tests.sh
fi

command -v node >/dev/null 2>&1 ||
    fail "Node.js is required for the WASM and RISC-V checks."
QEMU_RISCV32="${QEMU_RISCV32:-qemu-riscv32}"
command -v "$QEMU_RISCV32" >/dev/null 2>&1 &&
    "$QEMU_RISCV32" --version >/dev/null 2>&1 ||
    fail "RISC-V QEMU is required. Install qemu-user or set QEMU_RISCV32 to the qemu-riscv32 executable."
export QEMU_RISCV32
command -v cmp >/dev/null 2>&1 || fail "cmp is required to compare the seed generations."

if command -v sha256sum >/dev/null 2>&1; then
    hash256() { sha256sum "$@"; }
elif command -v shasum >/dev/null 2>&1; then
    hash256() { shasum -a 256 "$@"; }
else
    fail "sha256sum or shasum is required to verify the seed generations."
fi

SEED_DIR="$(mktemp -d "${TMPDIR:-/tmp}/burhan-generations.XXXXXX")"
trap 'rm -rf "$SEED_DIR"' 0
trap 'exit 129' 1
trap 'exit 130' 2
trap 'exit 143' 15

sh scripts/stdlib_release.sh --verify
node --test tests/wasm_backend.test.mjs tests/riscv_backend.test.mjs tests/riscv_emulator.test.mjs tests/riscv_accel.test.mjs tests/riscv_apps.test.mjs tests/marsad_csv.test.mjs tests/marsad.test.mjs tests/tap.test.mjs tests/kashaf.test.mjs tests/package-app.test.mjs tests/riscv_virt.test.mjs tests/portable_semantics.test.mjs tests/istalim.test.mjs tests/masar.test.mjs tests/linux_x86.test.mjs tests/linux_apps.test.mjs tests/linux_seed.test.mjs
cargo test --all-targets --features unit-tests

run_stage1_check() {
    source_file="$1"
    expected_output="$2"
    command_output="$(cargo run --quiet --bin burhan_bootstrap -- --run-stage1 "$source_file")"
    actual_output="$(printf '%s\n' "$command_output" |
        sed -n '/^--- خرج البرنامج المنفّذ في محاكي Rust ---$/,$p' |
        sed '1d')"
    if [ "$actual_output" != "$expected_output" ]; then
        printf 'Unexpected Stage-1 output for %s.\nExpected: %s\nActual:   %s\n' \
            "$source_file" "$expected_output" "$actual_output" >&2
        exit 1
    fi
    echo "Stage-1 output verified: $source_file"
}

check_generations() {
    target="$1"
    extension="$2"
    first="$SEED_DIR/$target/Seed-1.$extension"
    second="$SEED_DIR/$target/Seed-2.$extension"
    third="$SEED_DIR/$target/Seed-3.$extension"
    for seed in "$first" "$second" "$third"; do
        [ -f "$seed" ] && [ -s "$seed" ] ||
            fail "Missing or empty self-hosted seed: $seed"
    done

    hash256 "$first" "$second" "$third"
    cmp -s "$first" "$second" || fail "$target: Seed-1 and Seed-2 differ."
    cmp -s "$second" "$third" || fail "$target: Seed-2 and Seed-3 differ."
    echo "$target: Seed-1, Seed-2, and Seed-3 match byte for byte."
}

check_bootstrap_seed_size() {
    seed_size="$(wc -c < "$SEED_DIR/x86/Seed-1.bin" | tr -d ' ')"
    max_boot_payload_size=458752
    [ "$seed_size" -le "$max_boot_payload_size" ] ||
        fail "Bootstrap seed exceeds MAX_BOOT_PAYLOAD_SIZE: $seed_size > $max_boot_payload_size bytes."
    echo "Bootstrap seed size: $seed_size / $max_boot_payload_size bytes."
}

check_disk_image() {
    [ -f burhan.img ] || fail "burhan.img was not created."
    image_size="$(wc -c < burhan.img | tr -d ' ')"
    [ "$image_size" = "10485760" ] || fail "Unexpected ATA disk image size: $image_size"
    signature="$(od -An -tx1 -j510 -N2 burhan.img | tr -d ' \n')"
    [ "$signature" = "55aa" ] || fail "Invalid BIOS boot signature: $signature"
    echo "ATA disk image checks passed: 10 MiB and boot signature 55 AA."
}

run_stage1_check examples/stage1_variable.burhan ""
run_stage1_check examples/sovereign.burhan "سيادةسيادةسيادة"
run_stage1_check examples/stage1_control_flow.burhan "مسأبنصثطس"
run_stage1_check examples/first_release.burhan "دوردوردوردوردوراكتمل"

cargo run --quiet --bin burhan_bootstrap -- --self-host all "$SEED_DIR"
node tools/test-program.mjs apps/test_suite.burhan all
check_generations x86 bin
check_generations wasm wasm
check_generations riscv riscv
check_bootstrap_seed_size

printf '%s\n' 'احمل 5 في المسجل_الأول' | cargo run --quiet -- run apps/asm.burhan
cargo run --quiet -- build
check_disk_image
# Leave the sovereign Stage-1 image ready to boot.
cargo run --quiet
check_disk_image
if command -v qemu-system-i386 >/dev/null 2>&1; then
    cargo run --quiet --example verify_stage1_qemu
else
    echo "BIOS QEMU unavailable: skipped the independent BIOS checks."
fi

if command -v "${QEMU_SYSTEM_I386:-qemu-system-i386}" >/dev/null 2>&1 &&
    command -v python3 >/dev/null 2>&1 &&
    "${X86_AS:-as}" --32 --version >/dev/null 2>&1 &&
    "${X86_LD:-ld}" -V 2>/dev/null | grep -q elf_i386; then
    python3 tools/verify-seeds.py --output-dir "$SEED_DIR/independent" >"$SEED_DIR/independent-proof.json"
    cmp "$SEED_DIR/independent-proof.json" "$SEED_DIR/independent/proof.json"
    echo "Independent seed proof: x86, WASM, and RV32I match pinned bytes without Rust."
else
    echo "Independent x86 QEMU runner unavailable: needs QEMU, Python and GNU i386 binutils."
fi
