#!/bin/sh
set -eu
seed=${1:?pass a Linux x86-64 seed with --lower-map-v1}
case $seed in /*) ;; *) seed=$PWD/$seed ;; esac
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
trap 'exit 2' HUP INT TERM
cd "$tmp"
mkdir وحدات
printf 'دالة أصل()\n    أرجع 8\n    اطبع_سطر 9\nنهاية' > 'وحدات/فرع.burhan'
printf 'استورد "فرع.burhan"\nاستورد "فرع.burhan"\nدالة وسيط()\n    أرجع أصل()\nنهاية\n' > 'وحدات/وسط.burhan'
printf 'استورد "وحدات/وسط.burhan"\nاستورد "وحدات/فرع.burhan"\nاطبع_سطر وسيط()\n' > main.burhan
"$seed" --check main.burhan
"$seed" --lower main.burhan > plain
"$seed" --lower-map-v1 main.burhan > mapped
sed '1,/^BURHAN-IR$/d' mapped > ir
cmp plain ir
[ "$(head -n 1 mapped)" = 'BURHAN-LOWER-MAP 1' ]
[ "$(grep -Fxc "$(printf '3\tوحدات/فرع.burhan')" mapped)" = 1 ]
[ "$(grep -Fxc "$(printf '4\tوحدات/وسط.burhan')" mapped)" = 1 ]
[ "$(grep -Fxc "$(printf '3\tmain.burhan')" mapped)" = 1 ]
# Check that the actual IR anchor after the return maps to line 3 in the leaf.
awk '
    NR == 1 { next }
    $0 == "BURHAN-IR" { ir=1; next }
    !ir { source[++i]=$0; next }
    $1 == "خدمة" && $2 > 9000000 && $2 < 10000000 { at=$2-9000000 }
    $0 == "#=9" { if (source[at] == "3\tوحدات/فرع.burhan") ok++ }
    END { exit ok != 1 }
' mapped
printf '%s\n' 'lower-map-v1: PASS'
