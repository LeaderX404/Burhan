#!/bin/sh
# Preserve the P1 build entry point while using the single device-capable CPU.
set -eu
root=$(CDPATH='' cd -P "$(dirname "$0")/.." && pwd)
[ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] || {
    echo 'The x86 guest runner currently requires native Linux x86-64.' >&2; exit 1
}
[ "$#" = 1 ] || { echo 'Usage: sh x86/build.sh NEW_DIRECTORY' >&2; exit 2; }
BURHAN_TEST_X64=1 sh "$root/x86/emulator/build.sh" "$1"
mv -- "$1/x86emu" "$1/emulator"
