#!/bin/sh
# Reproduce the restricted application frontend via its actual successors.
set -eu
root=$(CDPATH='' cd -P "$(dirname "$0")/.." && pwd)
seed="$root/linux/x86_64/seed1"
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
trap 'exit 130' INT HUP TERM
source="$root/apps/compiler.burhan"
reference="$root/apps/compiler.stage1"
"$seed" --pack-ir "$reference" "$d/g0.brh"
"$seed" --package "$source" "$d/native.brh" >/dev/null
cmp "$d/g0.brh" "$d/native.brh"
cat > "$d/probe.burhan" <<'PROBE'
دالة ضعف(س)
    أرجع س * ٢
نهاية
اطبع ضعف(٢١)
PROBE
i=0
while [ "$i" -lt 3 ]; do
    next=$((i+1))
    "$seed" --run-app "$d/g$i.brh" < "$d/probe.burhan" > "$d/probe$i.ir"
    "$seed" --pack-ir "$d/probe$i.ir" "$d/probe$i.brh"
    [ "$("$seed" --run-app "$d/probe$i.brh")" = 42 ]
    cmp "$d/probe0.brh" "$d/probe$i.brh"
    "$seed" --run-app "$d/g$i.brh" < "$source" > "$d/g$next.ir"
    cmp "$reference" "$d/g$next.ir"
    "$seed" --pack-ir "$d/g$next.ir" "$d/g$next.brh"
    cmp "$d/g0.brh" "$d/g$next.brh"
    i=$next
done
echo 'تطابقت أجيال مترجم التطبيقات الثلاثة: النص وحزمة BRHAPP1 والثوابت، والخرج 42.'
