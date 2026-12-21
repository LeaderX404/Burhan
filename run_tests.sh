#!/bin/sh
# Native compiler and application qualification; no legacy fallback.
set -eu
cd "$(dirname "$0")"
[ "$#" -eq 0 ] || { echo 'Usage: sh run_tests.sh (historical reference: docs/LEGACY_RUST_REFERENCE.md)' >&2; exit 2; }
sh scripts/stdlib_release.sh --verify
sh scripts/verify_p1.sh
sh scripts/verify_p0.sh
node --test tests/native_retirement.test.mjs
