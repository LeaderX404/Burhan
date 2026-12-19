# حزمة تطبيق محمولة

يجمع ملف `.brp` مصدر تطبيق برهان بعد ربط وحداته المحلية ونتائج الترجمة المطلوبة. ليس ملف `.brh` القديم؛ `.brh` أحد المخرجات الممكنة داخل الحزمة. لا تحمل الحزمة سكربتات تثبيت أو استيرادًا من الشبكة.

```sh
node tools/package-app.mjs build apps/marsad.package.json /tmp/marsad.brp
node tools/package-app.mjs verify /tmp/marsad.brp
node tools/package-app.mjs extract /tmp/marsad.brp source /tmp/marsad.burhan
node tools/package-app.mjs extract /tmp/marsad.brp riscv /tmp/marsad.riscv
qemu-riscv32 /tmp/marsad.riscv < examples/data/marsad.csv
```

بيان التطبيق JSON بمفاتيح `name` و`version` و`entry` و`targets` فقط. نقطة الدخول ملف برهان داخل مجلد البيان ويمكنها استيراد وحدات محلية محصورة في مجلد المشروع. الأهداف المعروفة: `x86` و`wasm` و`riscv`. يستعمل البناء مترجمات برهان والبذور الحالية. يستعمل مضيف x86 الموجود لإخراج `.brh`، وNode لاستضافة خلفية WASM، وQEMU لتشغيل المترجم الأصلي لـ RV32I عند طلبه.

تضم الحزمة النص المربوط وبصمة SHA-256، وتضم كل قطعة تنفيذ بحجمها وبصمتها وبايتاتها Base64. ترتيب الكتابة ثابت ولا يوجد فيها وقت بناء أو مسار مطلق. يرفض التحقق الملف التالف، والتحقق والاستخراج **لا يشغّلان أي قطعة**. البصمة تكشف اختلاف البايتات عن البيان، لكنها ليست توقيعًا ولا تثبت هوية الناشر. لا يستبدل البناء أو الاستخراج ملفًا قائمًا.

إخراج `.brh` يعمل مع `cargo run -- exec FILE.brh`. ويمكن فتح المصدر المربوط في محرر برهان بلا إعداد وحدات إضافية. يحتاج WASM الناتج إلى مضيف يوفّر `burhan.svc`؛ ملف RV32I يُشغّل مباشرة عبر بيئة Linux/QEMU المناسبة.
