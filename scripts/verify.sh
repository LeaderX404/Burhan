#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ "${1:-}" == "--legacy-rust" ]]; then
    [[ $# == 1 ]] || exit 2
    cargo check --all-targets
    cargo test --all-targets --features unit-tests
    cargo run
else
    [[ $# == 0 ]] || { echo 'Usage: scripts/verify.sh [--legacy-rust]' >&2; exit 2; }
    sh scripts/verify_p1.sh
    sh scripts/verify_p0.sh
fi
