#!/usr/bin/env bash
set -euo pipefail

# Run from the repository root.
cargo fmt --all -- --check
cargo check --all-targets
cargo test --all-targets
cargo run
