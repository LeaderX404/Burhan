#!/usr/bin/env sh
set -eu
umask 022
export LC_ALL=C

# Compatibility: native users can invoke tools/burhan directly.
if [ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ]; then
    root=$(CDPATH='' cd -P "$(dirname "$0")/.." && pwd)
    case "${1:-}" in
        --verify) [ "$#" -eq 1 ] || exit 2; exec "$root/tools/burhan" verify-stdlib ;;
        --package) [ "$#" -eq 2 ] || exit 2; exec "$root/tools/burhan" stdlib-package "$2" ;;
    esac
fi

usage() {
    echo "Usage: sh scripts/stdlib_release.sh --verify | --package PATH.tar.gz" >&2
    exit 2
}

case "${1:-}" in
    --verify) [ "$#" -eq 1 ] || usage ;;
    --package)
        [ "$#" -eq 2 ] || usage
        case "$2" in
            /*) destination="$2" ;;
            *) destination="$(pwd)/$2" ;;
        esac
        [ ! -e "$destination" ] || { echo "Refusing to replace $destination" >&2; exit 1; }
        ;;
    *) usage ;;
esac

cd "$(dirname "$0")/.."
version="$(cat stdlib/VERSION)"
printf '%s\n' "$version" | grep -Eq '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$' ||
    { echo "Invalid standard-library version" >&2; exit 1; }

if command -v sha256sum >/dev/null 2>&1; then
    digest() { sha256sum "$@"; }
elif command -v shasum >/dev/null 2>&1; then
    digest() { shasum -a 256 "$@"; }
else
    echo "SHA-256 verification requires sha256sum or shasum" >&2
    exit 1
fi

# Fixed allowlist: the archive never includes runtime artifacts, credentials,
# checkout history, or files named by the manifest.
set -- "$@" apps/lib/text.burhan apps/lib/csv.burhan apps/lib/money.burhan \
    apps/lib/istidlal.burhan stdlib/VERSION stdlib/README.md stdlib/compatibility.burhan
mode="$1"
shift
if [ "$mode" = "--package" ]; then shift; fi
actual="$(digest "$@")"
expected="$(cat stdlib/SHA256SUMS)"
[ "$actual" = "$expected" ] || { echo "Standard-library hash manifest mismatch" >&2; exit 1; }
printf 'Burhan standard library %s: integrity verified.\n' "$version"
[ "$mode" = "--package" ] || exit 0

temp="$(mktemp -d)"
trap 'rm -rf "$temp"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
root="burhan-stdlib-$version"
for entry in "$@" stdlib/SHA256SUMS; do
    mkdir -p "$temp/$root/$(dirname "$entry")"
    cp "$entry" "$temp/$root/$entry"
done
# Hash the copies too: the exported snapshot must match the verified sources.
(cd "$temp/$root" && digest -c stdlib/SHA256SUMS)
tar --format=ustar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner \
    -cf "$temp/library.tar" -C "$temp" "$root"
gzip -n -c "$temp/library.tar" > "$temp/library.tar.gz"
(set -C; cat "$temp/library.tar.gz" > "$destination")
printf 'Created %s\n' "$destination"
