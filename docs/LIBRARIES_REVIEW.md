# مراجعة مكتبات برهان على Linux x86-64

تجمع المراجعة HTTP وJSON والإحصاء والسجل والأخطاء. أصبحت واجهات
الشبكة والمكتبات الجديدة جزءًا من بذرة Linux/x86-64 الرسمية. لا يلزم
مترجم اختياري. يبقى HTTP محليًا؛ TCP الرقمي يدعم IPv4 الصريح دون TLS.

## اختبار البذرة القياسية

من جذر المستودع:

```sh
env -i PATH=/not-present ./tools/burhan verify-x64 /tmp/burhan-x64-check
out="$(mktemp -d)"
seed="$PWD/linux/x86_64/seed1"
PATH=/not-present "$seed" tests/json.burhan -o "$out/json"
PATH=/not-present "$seed" tests/stats.burhan -o "$out/stats"
PATH=/not-present "$seed" stdlib/compatibility.burhan -o "$out/compatibility"
PATH=/not-present "$out/json"
PATH=/not-present "$out/stats"
PATH=/not-present "$out/compatibility"
```

## برنامج الدرجات الذي يستخدم المكتبات الثلاث

استخدم البذرة الرسمية باتباع [دليل HTTP](../packages/http/README.md).
باستخدام المتغيرات `D` و`P` و`S` نفسها في الدليل:

```sh
PATH=/not-present "$S" "$P/grades-server.burhan" -o "$D/grades-server"
PATH=/not-present "$S" "$P/grades-client.burhan" -o "$D/grades-client"
PATH=/not-present "$D/grades-server" 30818
```

بعد ظهور «جاهز»، شغّل العميل من طرفية أخرى (اضبط `D` على مجلد
البناء نفسه):

```sh
PATH=/not-present "$D/grades-client" 30818
```

يرسل العميل أربع درجات، ويتحقق من رد `200` بمتوسط 84.5 ووسيط 86.5،
ثم يتحقق من ردّي `400`: أحدهما لنص JSON ناقص والآخر لقيمة غير عددية.
يتوقف الخادم التجريبي بعد الطلب الثالث. تُبقي المعاينة نسخة المكتبة
المثبّتة 0.1.0 والأهداف الأخرى دون تغيير.
