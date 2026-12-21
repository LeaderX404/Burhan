#!/usr/bin/env sh
#
# Build, regenerate, and verify the Burhan bootstrap compiler and ATA PIO image.
# Run with: sh run_tests.sh

set -eu

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR"

sh scripts/stdlib_release.sh --verify

# Prefer the sovereign guest and hosted targets. The old Rust/device suite
# remains available explicitly; we do not claim equivalent device coverage.
if [ "${1:-}" != "--legacy-rust" ]; then
    [ "$#" = 0 ] || { echo 'Usage: sh run_tests.sh [--legacy-rust]' >&2; exit 2; }
    sh scripts/verify_p1.sh
    sh scripts/verify_p0.sh
    exit 0
fi
[ "$#" = 1 ] || { echo 'Usage: sh run_tests.sh [--legacy-rust]' >&2; exit 2; }

if command -v node >/dev/null 2>&1; then
    node --test tests/wasm_backend.test.mjs tests/riscv_backend.test.mjs tests/riscv_emulator.test.mjs tests/riscv_accel.test.mjs tests/riscv_apps.test.mjs tests/logic_sovereign.test.mjs
else
    echo "Node unavailable: skipped the separate WASM and RISC-V checks."
fi

MAX_BOOT_PAYLOAD_SIZE=458752

check_bootstrap_seed_size() {
    if [ ! -f src/bin/bootstrap_compiler.bin ]; then
        echo "src/bin/bootstrap_compiler.bin was not generated." >&2
        return 1
    fi

    seed_size="$(wc -c < src/bin/bootstrap_compiler.bin | tr -d ' ')"
    if [ "$seed_size" -gt "$MAX_BOOT_PAYLOAD_SIZE" ]; then
        over_by=$((seed_size - MAX_BOOT_PAYLOAD_SIZE))
        echo "Bootstrap seed exceeds MAX_BOOT_PAYLOAD_SIZE: $seed_size > $MAX_BOOT_PAYLOAD_SIZE (over by $over_by bytes)." >&2
        return 1
    fi

    echo "Bootstrap seed size: $seed_size / $MAX_BOOT_PAYLOAD_SIZE bytes."
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum compiler.burhan src/bin/bootstrap_compiler.bin
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 compiler.burhan src/bin/bootstrap_compiler.bin
    fi
}

check_stage1_output() {
    source_file="$1"
    expected_output="$2"
    command_output="$3"

    actual_output="$(printf '%s\n' "$command_output" |
        sed -n '/^--- خرج البرنامج المنفّذ في محاكي Rust ---$/,$p' |
        sed '1d')"

    if [ "$actual_output" != "$expected_output" ]; then
        echo "Unexpected Stage-1 output for $source_file." >&2
        echo "Expected: $expected_output" >&2
        echo "Actual:   $actual_output" >&2
        return 1
    fi

    echo "Stage-1 output verified: $source_file"
}

run_native_stage1_check() {
    source_file="$1"
    expected_output="$2"
    output="$(cargo run --quiet --bin burhan_bootstrap -- --run-stage1 "$source_file")"
    check_stage1_output "$source_file" "$expected_output" "$output"
}

run_docker_stage1_check() {
    source_file="$1"
    expected_output="$2"
    output="$(docker run --rm --entrypoint cargo -v "$SCRIPT_DIR:/workspace" burhan-rust run --quiet --bin burhan_bootstrap -- --run-stage1 "$source_file")"
    check_stage1_output "$source_file" "$expected_output" "$output"
}

check_disk_image() {
    if [ ! -f burhan.img ]; then
        echo "burhan.img was not created." >&2
        return 1
    fi

    image_size="$(wc -c < burhan.img | tr -d ' ')"
    if [ "$image_size" != "10485760" ]; then
        echo "Unexpected ATA disk image size: $image_size" >&2
        return 1
    fi

    signature="$(od -An -tx1 -j510 -N2 burhan.img | tr -d ' \n')"
    if [ "$signature" != "55aa" ]; then
        echo "Invalid BIOS boot signature: $signature" >&2
        return 1
    fi

    echo "ATA disk image checks passed: 10 MiB and boot signature 55 AA."
}

if command -v cargo >/dev/null 2>&1; then
    echo "Rust toolchain found. Regenerating the bootstrap seed..."
    cargo run --quiet --bin burhan_bootstrap -- --rebuild-seed
    check_bootstrap_seed_size

    # Run tests after regenerating the seed so include_bytes! embeds the current artifact.
    cargo test --all-targets --features unit-tests

    run_native_stage1_check examples/stage1_variable.burhan ""
    run_native_stage1_check examples/sovereign.burhan "سيادةسيادةسيادة"
    run_native_stage1_check examples/stage1_control_flow.burhan "مسأبنصثطس"
    run_native_stage1_check examples/first_release.burhan "دوردوردوردوردوراكتمل"
    # Generate Seed-2 from Seed-1, then Seed-3 from Seed-2, and verify all three generations.
    cargo run --quiet --bin burhan_bootstrap -- --self-host
    printf '%s\n' 'احمل 5 في المسجل_الأول' | cargo run --quiet -- run apps/asm.burhan
    cargo run --quiet -- build
    check_disk_image
    # Leave the sovereign Stage-1 image ready to boot.
    cargo run --quiet
    check_disk_image
    if command -v qemu-system-i386 >/dev/null 2>&1; then
        cargo run --quiet --example verify_stage1_qemu
    else
        echo "QEMU unavailable: skipped the independent BIOS checks."
    fi
elif command -v docker >/dev/null 2>&1; then
    echo "Cargo not found. Using the repository Dockerfile..."
    docker build -t burhan-rust .

    docker run --rm --entrypoint cargo -v "$SCRIPT_DIR:/workspace" burhan-rust run --quiet --bin burhan_bootstrap -- --rebuild-seed
    check_bootstrap_seed_size

    # Run tests after regenerating the seed so include_bytes! embeds the current artifact.
    docker run --rm --entrypoint cargo -v "$SCRIPT_DIR:/workspace" burhan-rust test --all-targets --features unit-tests

    run_docker_stage1_check examples/stage1_variable.burhan ""
    run_docker_stage1_check examples/sovereign.burhan "سيادةسيادةسيادة"
    run_docker_stage1_check examples/stage1_control_flow.burhan "مسأبنصثطس"
    run_docker_stage1_check examples/first_release.burhan "دوردوردوردوردوراكتمل"
    # Generate Seed-2 from Seed-1, then Seed-3 from Seed-2, and verify all three generations.
    docker run --rm --entrypoint cargo -v "$SCRIPT_DIR:/workspace" burhan-rust run --quiet --bin burhan_bootstrap -- --self-host
    docker run --rm --entrypoint cargo -v "$SCRIPT_DIR:/workspace" burhan-rust run --quiet -- build
    check_disk_image
    docker run --rm --entrypoint cargo -v "$SCRIPT_DIR:/workspace" burhan-rust run --quiet
    check_disk_image
    docker run --rm --entrypoint cargo -v "$SCRIPT_DIR:/workspace" burhan-rust run --quiet --example verify_stage1_qemu
else
    echo "No Rust/Cargo or Docker installation was found." >&2
    echo "Install Rust, then run: sh run_tests.sh" >&2
    exit 127
fi
