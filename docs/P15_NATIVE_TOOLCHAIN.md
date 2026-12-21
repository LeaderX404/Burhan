# P15 — إغلاق مسار أدوات البناء الأصلية

الهدف إزالة Shell وJavaScript من سلسلة بناء برهان نفسها، لا إخفاء
اللغات الأخرى من إحصاءات GitHub، ولا حذف اختبارات المرجع المستقل.

## أوامر الإصدار

من جذر المستودع على Linux/x86-64، ولكل أمر مجلد خرج جديد:

```sh
env -i PATH=/not-present ./tools/burhan verify /tmp/burhan-native
env -i PATH=/not-present ./tools/burhan verify-target i386 /usr/bin/qemu-i386 /tmp/i386-proof
env -i PATH=/not-present ./tools/burhan verify-target rv32 /usr/bin/qemu-riscv32 /tmp/rv32-proof
env -i PATH=/not-present ./tools/burhan verify-target rv32i /usr/bin/qemu-riscv32 /tmp/rv32i-proof
env -i PATH=/not-present ./tools/burhan verify-target arm64 /usr/bin/qemu-aarch64 /tmp/arm64-proof
env -i PATH=/not-present ./tools/burhan verify-runtime wasm /tmp/wasm-runtime
```

يُترجم `tools/native/target_tests.burhan` ببرهان ضمن المدير
`tools/burhan`. يستدعي كل مترجم عبر `execve` بمعاملات صريحة،
ويحفظ ملفات الأجيال `g2/seed` و`g3/seed` والملفات الوسيطة.
يحسب SHA-256 ويقارن البايتات داخل برهان. لا يوجد مسار ضمني إلى
Node أو Shell أو Rust أو C. RV32I يشترط QEMU مع `-cpu rv32i`،
ولا يقبل `native` لتجنب الاستدلال من ISA أشمل. ARM64 يولّد
الجيل الأول من مصدره بواسطة مضيف x86-64 ثم يشغّل ذلك الجيل
والأجيال التالية بواسطة QEMU/AArch64. ليس هذا اختبار عتاد حقيقي.

```sh
./tools/burhan rebuild-target i386 linux/x86/seed1 /usr/bin/qemu-i386 /tmp/i386-g2
./tools/burhan compile-target i386 /usr/bin/qemu-i386 linux/x86/seed1 examples/hello.burhan /tmp/hello.i386
./tools/burhan build-emulator-i386 /usr/bin/qemu-i386 /tmp/emulator-i386
./tools/burhan build-bios-apps-i386 /usr/bin/qemu-i386 /tmp/bios-i386
./tools/burhan build-emulator /tmp/emulator-x64
./tools/burhan build-bios-apps /tmp/bios-x64
./tools/burhan bios-image examples/sovereign.burhan /tmp/burhan.img --vga
./tools/burhan boot-demo examples/sovereign.burhan /tmp/demo.img /usr/bin/qemu-system-i386
./tools/burhan stdlib-package /tmp/stdlib.tar.gz
```

## Wasm: المحرك الأصلي والمقارنة المستقلة

- **تشغيل أصلي:** `verify-runtime wasm` ينفذ 12 حالة بواسطة
  مشغّل Wasm المكتوب ببرهان. يدعم ABI السيادي، لا Wasm العام.
- **إعادة الاستضافة بالمفسر الأصلي (تجريبي):** الأمران الآتيان
  يعيدان بناء المترجم والمشغّل من المصادر دون نسخ البذرة.
  كلفة التفسير كبيرة؛ رفعنا مهلة خطوة بناء موثوقة إلى 3600 ثانية
  (مع بقاء الوقود المحدود). لا يُحسب بدء السلسلة إثباتًا كاملًا.
- **مرجع مستقل:** يستخدم التنفيذ الحقيقي لوحدات Wasm عبر محرك
  WebAssembly في Node المُحدّد صراحة. كل الربط والبناء والمقارنة
  يديرها برهان؛ Node هنا ناقل ABI ومحرك تنفيذ مستقل، لا مُترجم برهان.

```sh
./tools/burhan verify-wasm-generations /tmp/wasm-native
./tools/burhan rebuild-x64-wasm wasm/sovereign/seed1.wasm /tmp/x64-wasm-native
./tools/burhan verify-wasm-reference /usr/bin/node /tmp/wasm-reference
./tools/burhan rebuild-x64-wasm-reference /usr/bin/node wasm/sovereign/seed1.wasm /tmp/x64-wasm-reference
cmp linux/x86_64/seed1 /tmp/x64-wasm-reference/seed
```

لا تجعل بوابة CI التجريبية البطيئة إثباتًا أخضر تلقائيًا؛
تُشغّل يدويًا فقط. أما بوابة CI العادية فتحتفظ بتأهيل
محرك WebAssembly المستقل وبتشغيل البرامج على المشغّل الأصلي.

## الجرد الحقيقي

- أزيلت 25 من 26 ملفات `.sh`، وقُلبت أوامر بناء واختبار
  الأهداف إلى المدير الأصلي.
- نُقلت 12 أداة JavaScript قديمة إلى `tests/reference/`
  للمقارنة فقط، **لم تُحذف شفرتها باعتبار النقل حذفًا**.
  وحُذف اختبار `tests/linux_runtime.test.mjs` بعد نقل كل
  حالاته الـ12 وتحقق التنفيذ على الأهداف الستة ببرهان.
- بقيت 45 ملفات JS/MJS: 41 ملفات اختبارات/مراجع و4 ملفات
  لواجهة المتصفح (`burhan-ui.js`، `burhan-worker.js`،
  `sales-demo.js`، `wasm/sovereign/browser.mjs`).
- بقي Shell واحد: `tests/reference/linux/x86/verify-guest.sh`
  لاختبار Linux حقيقي داخل QEMU مع kernel وBusyBox خارجيين.
  لا يستدعيه مدير برهان؛ لم يتوفر bzImage لإعادة تأهيله.
- لم نعدل `.gitattributes` أو نسَب اللغات. YAML الخاص بـCI
  وDocker يصفان تشغيل الأدوات وإعداد نظام التشغيل، لا يترجمان
  لغة برهان. المراجع المستقلة تحتاج أدواتها الخارجية.

## إثبات محلي — 21 ديسمبر 2026

تمت مقارنة Seed-1 وSeed-2 وSeed-3 داخل برهان، لا مقارنة
إعادة إنتاج متقاطعة على مضيف واحد:

| الهدف | SHA-256 لكل جيل متطابق |
|---|---|
| Linux/i386 | `b305c9262653f029e7bc0510fc0f05f6f9b951a0f8528201fc6d16023419cb80` |
| RV32IMFD | `97b2ebaa185226957639f4431013e25c376b070d1b5fc3a6c4adab34a24aaa9c` |
| RV32I | `aec8d24c2cdfa3ce59e040699032b684c7a45283dced987c64b40ceca6c19d38` |
| AArch64 | `4125b170872f22fbf234e9fb85112014fc5c78458f02f090e8246e17a2871884` |
| Linux/x86-64 | `bf3a19345bec165b4f8faccf031e534f12e6db015449f57a1f5a73d6ce3468dc` |

وبواسطة محرك WebAssembly المستقل، تطابقت بذور Wasm الثلاث
بالبصمة `ed2a992c707d286463da31ef8a6bcbc11b49e2a33a5d9e530c0e8cb8d99a4103`
وتطابق الناتج من Wasm إلى x86-64 بالبصمة المثبتة في الجدول.
هذا دليل استضافة ذاتية للمترجم، وليس دليلًا على اكتمال الاستضافة عبر
مفسّر برهان الأصلي. خرج النواة x64 من المسار الأصلي التجريبي
يطابق مرجع المحرك المستقل بايتًا ببايت.

نجحت 72 حالة وقت تشغيل (12 في كل هدف من الأهداف الستة)،
وتطبيقات ARM64 (الإحصاء والسجل والمصفوفة والقياس والمعادلات
وUnicode وقناتا الخرج والتشخيص)، وبوابة المضيف الأصلية الكاملة
والمرجع العددي RV32I: 31,445 عملية binary64 مطابقة بالضبط.
نجحت 90 حالة استدلال (18 على كل من i386 وx64 وRV32 وRV32I وWasm).
نجحت مقارنة VGA العربية الفعلية: 64,000 بايت من framebuffer
و60 بكسل مضاء. ونجحت مجموعة BIOS والمحاكي والضيف (87 اختبارًا، صفر تخطٍ)،
ومجموعة Linux المستقلة (20)، وRISC-V (24)، والمكتبات والأمان (35).
ونجح اختبار إعادة إنتاج مدير البناء نفسه.

لم يُستخدم نجاح GitHub Actions كدليل. تأهيل العتاد الحقيقي،
Linux-kernel guest، وإثبات كامل للأجيال بواسطة مفسر Wasm الأصلي
مستقلة عن هذه النتائج.
