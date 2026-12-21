#!/bin/sh
# Execute the compiler on ARM64 (native or through QEMU); cross-emission alone is insufficient.
set -eu
if [ "$#" -gt 1 ]; then
    echo 'Usage: sh linux/arm64/verify.sh [ARM64_SEED]' >&2
    exit 2
fi
here=$(CDPATH='' cd -P "$(dirname "$0")" && pwd)
root=$(CDPATH='' cd -P "$here/../.." && pwd)
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT HUP INT TERM
if [ "$#" = 1 ]; then
    seed=$(realpath "$1")
elif [ "$(uname -s)" = Linux ] && [ "$(uname -m)" = x86_64 ]; then
    # The first seed is built on the cross host only once. Never feed it to the ARM runner.
    (unset QEMU_AARCH64; sh "$here/rebuild.sh" "$root/linux/x86_64/seed1" "$out/g1")
    seed="$out/g1/seed"
else
    echo 'Provide a cross-emitted ARM64 seed on an ARM64 host' >&2
    exit 2
fi
if [ "$(uname -s)" != Linux ] || [ "$(uname -m)" != aarch64 ]; then
    QEMU_AARCH64=${QEMU_AARCH64:-qemu-aarch64}
    QEMU_AARCH64=$(command -v "$QEMU_AARCH64") || { echo 'ARM64 runner required' >&2; exit 1; }
    export QEMU_AARCH64
    run() { PATH=/not-present "$QEMU_AARCH64" "$@"; }
else
    unset QEMU_AARCH64
    run() { PATH=/not-present "$@"; }
fi
sh "$here/rebuild.sh" "$seed" "$out/g2"
sh "$here/rebuild.sh" "$out/g2/seed" "$out/g3"
cmp "$seed" "$out/g2/seed"
cmp "$out/g2/seed" "$out/g3/seed"
cmp "$out/g2/runtime.hex" "$out/g3/runtime.hex"
sha256sum "$seed" "$out/g2/seed" "$out/g3/seed"
echo 'cmp = 0; all ARM64 compiler and runtime bytes reproduced'
BURHAN_TEST_ARM64=1 BURHAN_TEST_SEED="$out/g3/seed" node --test "$root/tests/linux_runtime.test.mjs"
for name in stats logging; do
    run "$out/g3/seed" "$root/tests/$name.burhan" -o "$out/$name"
    run "$out/$name"
done
run "$out/g3/seed" "$root/حزم/مصفوفة/اختبار_مصفوفة.burhan" -o "$out/matrix"
run "$out/matrix"
run "$out/g3/seed" "$root/apps/qiyas.burhan" -o "$out/qiyas"
result=$(printf '%s\n' 'كل إنسان فان' 'سقراط إنسان' | run "$out/qiyas")
printf '%s\n' "$result" | grep -Fx 'النتيجة: سقراط فان'
run "$out/g3/seed" "$root/apps/muadalat.burhan" -o "$out/muadalat"
result=$(printf '%s\n' '2س + 3 = 7' | run "$out/muadalat")
[ "$result" = 'الحل: س = 2' ]
# Unicode scalar round-trip; invalid scalar and multi-character text rejected.
printf '%s\n' 'اطبع_سطر رمز_محرف(محرف_رمز(1114111)) == 1114111 و محرف_رمز(55296) == لاشيء و رمز_محرف("أب") == لاشيء' > "$out/unicode.burhan"
run "$out/g3/seed" "$out/unicode.burhan" -o "$out/unicode"
[ "$(run "$out/unicode")" = 'حق' ]
# Separate stdout and stderr, including UTF-8.
printf '%s\n' 'اطبع_سطر اكتب_تشخيص_لينكس("تشخيص")' > "$out/diagnostic.burhan"
run "$out/g3/seed" "$out/diagnostic.burhan" -o "$out/diagnostic"
run "$out/diagnostic" > "$out/stdout" 2> "$out/stderr"
[ "$(cat "$out/stdout")" = 'حق' ]
[ "$(cat "$out/stderr")" = 'تشخيص' ]
echo 'ARM64 application and library gate passed.'
