# مراجعة مكتبات برهان على Linux x86-64

تجمع هذه المراجعة HTTP وJSON والإحصاء. تتضمن بذرة Linux الأصلية
`برهان/جيسون` و`برهان/إحصاء`. يبقى HTTP اختيارياً: لا تضيف البذرة
القياسية خدمات مقابس، وتُبنى نسخة الشبكة في مجلد مؤقت. التنفيذ والتجارب
ببرهان، والاتصال محلي على `127.0.0.1`، ولا يوجد HTTPS في هذه المعاينة.

## اختبار البذرة القياسية

من جذر المستودع:

```sh
sh linux/x86_64/verify.sh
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

ابنِ المترجم الشبكي الاختياري باتباع [دليل HTTP](../packages/http/README.md).
باستخدام المتغيرين `D` و`P` نفسيهما في الدليل:

```sh
PATH=/not-present "$D/برهان-http" "$P/grades-server.burhan" -o "$D/grades-server"
PATH=/not-present "$D/برهان-http" "$P/grades-client.burhan" -o "$D/grades-client"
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
