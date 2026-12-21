#!/bin/sh
# The gate is intentionally fail-closed; an unsupported runner is not a pass.
set -eu
here=$(CDPATH='' cd -P "$(dirname "$0")" && pwd)
[ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ] || {
    echo 'Native x86-64 Linux required' >&2; exit 1;
}
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT HUP INT TERM
(cd "$here"; sha256sum -c SHA256SUMS)
sh "$here/rebuild.sh" "$here/seed1" "$out/g2"
sh "$here/rebuild.sh" "$out/g2/seed" "$out/g3"
cmp "$here/seed1" "$out/g2/seed"
cmp "$out/g2/seed" "$out/g3/seed"
for file in link-core core.burhan core link-runtime runtime.burhan runtime.hex link-seed bootstrap.burhan compiler.burhan bootstrap; do
    cmp "$out/g2/$file" "$out/g3/$file"
done
sha256sum "$here/seed1" "$out/g2/seed" "$out/g3/seed"
printf '%s\n' 'cmp = 0: complete native compiler and runtime reproduced'
