#!/bin/sh
# Cross-build the protected-mode word-core emulator, no Rust or assembler.
set -eu
root=$(CDPATH='' cd -P "$(dirname "$0")/.." && pwd)
[ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] || {
    echo 'The x86 guest runner currently requires native Linux x86-64.' >&2
    exit 1
}
[ "$#" = 1 ] || { echo 'Usage: sh x86/build.sh NEW_DIRECTORY' >&2; exit 2; }
mkdir "$1"
out=$(CDPATH='' cd -P "$1" && pwd)
seed="$root/linux/x86_64/seed1"
"$seed" "$root/linux/x86_64/link_core.burhan" "$out/link-core"
"$out/link-core" "$root" > "$out/core.burhan"
"$seed" "$out/core.burhan" "$out/core"
"$out/core" < "$root/x86/emulator.burhan" > "$out/runtime.hex"
"$seed" "$root/x86/link.burhan" "$out/link-source"
"$out/link-source" "$root" > "$out/link.burhan"
"$seed" "$out/link.burhan" "$out/link"
"$out/link" "$out/runtime.hex" "$out/emulator"
