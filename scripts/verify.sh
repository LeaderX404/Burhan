#!/usr/bin/env bash
set -euo pipefail

# Run from the repository root.
cargo check --all-targets
cargo test --all-targets --features unit-tests
cargo run
