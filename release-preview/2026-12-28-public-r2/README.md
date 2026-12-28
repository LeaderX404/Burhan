# برهان | Burhan — الإصدار التشغيلي 2026-12-28، المراجعة 2

حزمة البداية الأصلية على Linux x86-64، وأرشيف المصدر الكامل من الدمج الفعلي [#162](https://github.com/LeaderX404/Burhan/pull/162) عند الالتزام `bce4d9fbe51143fe753a6605ce0e9db19b836f99` والشجرة `94f865f8837f346db1a0c9ea2ab9a929a5063cb5`. هذه الشجرة تطابق رأس التأهيل الذي نجحت عليه المسارات الخمسة كاملة.

## الجديد
- برهنة الباقي الصحيح، بما فيها هوية الباقي عندما يكون أكبر قدر للمقسوم أصغر قطعًا من أصغر قدر للمقسوم عليه المثبت غير الصفري؛ رفض المساواة غير المثبتة والصفر المحتمل.
- استعادة هامش حزمة المترجم: 97477/98304 بايت دون رفع السقف؛ وإصلاح تمرير الجذر الصريح للأداة.
- تحسينات الدفعة التزايدية المقيدة وCPU وسياسات الدقة المختلطة من المراحل المدمجة السابقة. حزمة البداية ليست أداة الدفعة المنفصلة ولا تأهيل GPU/NPU مادي.
- لا تتضمن الحزمة مرشحي استرداد الذاكرة الجدد أو التوسعات التزايدية التي لم تُدمج بعد.

## تشغيل
نزّل الأرشيف المطلوب وملف SHA256SUMS من هذا المجلد ذاته. تحقق من بصمته الخارجية:

```sh
sha256sum -c SHA256SUMS --ignore-missing &&
mkdir burhan-r2 &&
tar -xzf Burhan-Linux-x86_64.tar.gz -C burhan-r2 &&
cd burhan-r2 &&
sha256sum -c SHA256SUMS &&
./burhan مرحبا.برهان -o hello &&
./hello
```

الخرج المتوقع: `13`.

## مثال القيد المبرهن

```text
دالة حساب(س: صحيح حيث س >= 3 و س <= 5، ص: صحيح حيث ص >= 7 و ص <= 9): صحيح حيث الناتج >= 3 و الناتج <= 5
    أرجع س % ص
نهاية
اطبع في سطر حساب(5، 7)
```

الخرج المتوقع `5`. إذا اتسع مجال المقسوم حتى 7 وبقي مجال المقسوم عليه 7–9، لا يثبت القيد نفسه عمومًا؛ يُرفض بـR002 قبل إنشاء التنفيذي. لا يدّعي هذا الاختبار برهنة كل الكود.

## أدلة التأهيل
- [المترجم الأصلي](https://github.com/LeaderX404/Burhan/actions/runs/52219435158)
- [BIOS فعلي](https://github.com/LeaderX404/Burhan/actions/runs/52219435145)
- [العتاد](https://github.com/LeaderX404/Burhan/actions/runs/52219435152)
- [التزايد](https://github.com/LeaderX404/Burhan/actions/runs/52219435153)
- [المسارات السيادية وأجيال Wasm](https://github.com/LeaderX404/Burhan/actions/runs/52219435148)

مطابقة 1342 مسارًا من المصدر، نسختان حتميتان لكل أرشيف، اختبار الحزمة المستخرجة في مسار يحوي مسافات: نحو طبيعي 150، هوية الباقي 5 ومجال مفتوح 4، ورفض R002 قبل ملف تنفيذي. تفصيل البوابات والبصمات وحدود التأهيل في `qualification.json`. فحوص الدفع بعد الدمج جارية عند إنشاء الإيصال؛ نجاح الرأس المثبت مستقل عن حالة تلك الفحوص اللاحقة.

حزمة البداية Linux x86-64 فقط؛ لا تأهيل Windows/WSL، ولا ضمان أمان ذاكرة مطلق أو سرعة C أو GPU/NPU مادي.

### English
Revision 2 provides a deterministic Linux x86-64 starter and the exact source tree of merged #162. All five hosted workflows passed on the integration head, whose tree is identical to the verified merge tree. Verify the outer and inner SHA-256 manifests before use. The starter is not the separate bounded incremental batch tool; unmerged candidates, Windows/WSL and physical GPU/NPU execution are not included in its qualification.
