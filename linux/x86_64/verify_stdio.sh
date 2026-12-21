#!/bin/sh
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
[ "$#" -eq 1 ] || { echo 'usage: sh verify_stdio.sh /path/to/seed' >&2; exit 2; }
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
"$1" "$root/stdio_test.burhan" -o "$tmp/test" >/dev/null
printf 'header\r\nع🙂!' | "$tmp/test" >"$tmp/out"
printf 'stdio OK\n' >"$tmp/want"
cmp "$tmp/want" "$tmp/out"
"$tmp/test" eof < /dev/null
if printf 'a' | "$tmp/test" short >"$tmp/out" 2>"$tmp/err"; then
    echo 'partial EOF unexpectedly succeeded' >&2
    exit 1
fi
test ! -s "$tmp/out"
grep -q 'انتهى إدخال الطرفية قبل الطول المطلوب' "$tmp/err"
echo 'PASS: buffered stdin, exact UTF-8 bytes, clean and partial EOF'
