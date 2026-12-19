#!/bin/sh
set -eu
here=$(CDPATH='' cd -P "$(dirname "$0")" && pwd)
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT HUP INT TERM
(cd "$here"; sha256sum -c SHA256SUMS)
sh "$here/rebuild.sh" "$here/seed1.wasm" "$out/g2"
sh "$here/rebuild.sh" "$out/g2/seed.wasm" "$out/g3"
cmp "$here/seed1.wasm" "$out/g2/seed.wasm"
cmp "$out/g2/seed.wasm" "$out/g3/seed.wasm"
cmp "$out/g2/runtime.parts" "$out/g3/runtime.parts"
sha256sum "$here/seed1.wasm" "$out/g2/seed.wasm" "$out/g3/seed.wasm"
echo 'cmp = 0; all runtime and compiler bytes reproduced'
