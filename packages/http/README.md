# مكتبة HTTP الأصلية لبرهان

العميل والخادم ومحلّل HTTP وطبقة المقابس وأداة تجهيز المترجم مكتوبة ببرهان.
يستدعي التطبيق Linux مباشرةً من ملف ELF64 الناتج: لا Go ولا Rust ولا
Node ولا C ولا مكتبة نظام وسيطة في بناء الحزمة أو تشغيلها. تستخدم خطوات
الطرفية أدناه صدفة النظام لترتيب الأوامر فقط.

الحزمة اختيارية. تبني نسخة منفصلة من مترجم برهان الأصلي لـLinux x86-64
تضيف خدمات المقابس، دون تعديل مصدر المترجم الأم أو بذرة الإصدار. تستورد
التطبيقات الملف المجاور `استورد "http.burhan"`.

## بناء النسخة الاختيارية

من جذر المستودع على Linux x86-64، اختر مجلد بناء جديدًا:

```sh
R="$PWD"
P="$R/packages/http"
D="$(mktemp -d)"
S="$R/linux/x86_64/seed1"

PATH=/not-present "$S" "$R/linux/x86_64/link_core.burhan" -o "$D/link-core"
PATH=/not-present "$D/link-core" "$R" > "$D/core.burhan"
PATH=/not-present "$S" "$D/core.burhan" -o "$D/core"
PATH=/not-present "$S" "$R/linux/x86_64/link_runtime.burhan" -o "$D/link-runtime"
PATH=/not-present "$S" "$P/prepare.burhan" -o "$D/prepare"
od -An -v -tx1 "$R/src/bin/bootstrap_compiler.bin" | tr -d ' \n' > "$D/stage1.hex"
PATH=/not-present "$D/link-runtime" "$R" "$D/stage1.hex" > "$D/base-runtime.burhan"
PATH=/not-present "$D/prepare" runtime "$P/transport.burhan" < "$D/base-runtime.burhan" > "$D/runtime.burhan"
PATH=/not-present "$D/core" < "$D/runtime.burhan" > "$D/runtime.hex"
PATH=/not-present "$S" "$R/linux/x86_64/link_seed.burhan" -o "$D/link-seed"
PATH=/not-present "$D/link-seed" "$R" "$D/runtime.hex" > "$D/base-compiler.burhan"
PATH=/not-present "$D/prepare" compiler < "$D/base-compiler.burhan" > "$D/compiler.burhan"
PATH=/not-present "$S" "$D/compiler.burhan" -o "$D/برهان-http"
```

## التحقق والتجربة

```sh
PATH=/not-present "$D/برهان-http" "$P/verify.burhan" -o "$D/verify"
PATH=/not-present "$D/verify"
PATH=/not-present "$D/برهان-http" "$P/demo-server.burhan" -o "$D/server"
PATH=/not-present "$D/برهان-http" "$P/demo-client.burhan" -o "$D/client"
PATH=/not-present "$D/server" 30818 4 &
server_pid=$!
sleep 1 # أو انتظر ظهور «جاهز» من الخادم
PATH=/not-present "$D/client" 30818
wait "$server_pid"
```

في التجربة التفاعلية شغّل الخادم في طرفية وانتظر «جاهز»، ثم شغّل العميل
في أخرى لتجنّب سباق بدء الاستماع. يعرض العميل 200 مع JSON عربيًا، و201
مع نص عربي متعدد الأسطر، و404، وHEAD بلا متن. ينهي الخادم التجريبي العمل
بعد العدد المحدد من الاتصالات.

- `اطلب_HTTP(منفذ، طريقة، مسار، نوع، متن)` يعيد قاموسًا فيه الحالة والترويسات والمتن، أو `لاشيء` عند الفشل.
- `استقبل_HTTP(مقبس)` يقرأ الطلب، و`أجب_HTTP(مقبس، حالة، نوع، متن، رأس_فقط)` يكتب الرد. يختار التطبيق مساراته بحرية.
- الإصدار محلي فقط: العميل والخادم على `127.0.0.1`، وHTTP/1.1 باتصال واحد لكل طلب. يدعم متن UTF-8 حتى 64 KiB مع `Content-Length`، ومهلة خمول قدرها ثانيتان لكل عملية قراءة أو كتابة. لا يدعم TLS أو DNS أو الترميز المقطّع أو الترويسات المكررة أو الاتصال المستمر؛ ليس خادم إنتاج عام.

## تجربة HTTP مع JSON والإحصاء

يوضح [دليل المراجعة](../../docs/LIBRARIES_REVIEW.md) تشغيل برنامج الدرجات
بالمكتبات الثلاث. لا تتطلب التجربة تشغيلًا خارج الجهاز.
