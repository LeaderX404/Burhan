#!/usr/bin/env bash
set -euo pipefail
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
[[ "$(uname -s)" == Linux && "$(uname -m)" == x86_64 ]] || { echo 'Burhan starter requires Linux x86-64.' >&2; exit 1; }
seed="$root/لينكس/إكس86_64"
# The checksum must describe exactly the shipped seed; reject extra paths.
LC_ALL=C grep -Eq '^[0-9a-f]{64}  بذرة1$' "$seed/SHA256SUMS"
[[ "$(wc -l < "$seed/SHA256SUMS")" -eq 1 ]]
(cd "$seed" && sha256sum -c SHA256SUMS)
tmp="$(mktemp -d)"
trap 'rm -rf -- "$tmp"' EXIT
install -m 0755 -- "$seed/بذرة1" "$tmp/burhan"
printf 'اطبع_سطر 42\n' > "$tmp/hello.برهان"
(cd "$tmp" && ./burhan hello.برهان -o hello && [[ "$(./hello)" == 42 ]])
install -d -- "$root/.devcontainer/bin"
install -m 0755 -- "$tmp/burhan" "$root/.devcontainer/bin/burhan"
echo 'Burhan: checksum and program smoke test passed.'
