# برهان إلى WebAssembly

## الإثبات الصغير

انتقل العرض التاريخي ذو أمر الطباعة الواحد إلى [Burhan-IDE](https://github.com/LeaderX404/Burhan-IDE/tree/main/wasm/poc). المثال التالي يختبر المترجم الأصلي نفسه:

```sh
./tools/burhan run-wasm wasm/sovereign/seed1.wasm examples/wasm_hello.burhan /tmp/hello.wasm
od -An -tx1 -N8 /tmp/hello.wasm
# 00 61 73 6d 01 00 00 00
```

## السلسلة السيادية الحالية

```sh
./tools/burhan verify-wasm-generations /tmp/wasm-proof
./tools/burhan verify-runtime wasm /tmp/wasm-runtime
```

يشغّل برهان وحدات Wasm في مشغّله الأصلي، دون Node. هذا المشغّل تفسيري وقد تستغرق إعادة بناء مترجم كامل وقتًا طويلًا. انظر [P15](P15_NATIVE_TOOLCHAIN.md).

## البذرة التاريخية وواجهة burhan.svc

لم يتغير `compiler.burhan` أو `bootstrap_compiler.bin`: الملف الجذري
مخصّص لتجميع المرحلة الأولى. يبقى مُصدِر Wasm التاريخي
`wasm/compiler_wasm.burhan` ومحلّل التطبيقات `apps/compiler.burhan`.
يربطهما `tests/native/wasm-legacy/link.burhan` باستبدال نقطة الإخراج فقط.

```sh
env -i PATH=/not-present ./tools/burhan verify-legacy-wasm /tmp/legacy-proof
env -i PATH=/not-present ./tools/burhan compile-legacy-wasm examples/hello.burhan /tmp/legacy.wasm /tmp/legacy-build
```

يستخدم الإثبات مفسر Wasm الأصلي نفسه مع ملحق صغير خاص بالواجهة القديمة:
يفك أقسام الوحدة القديمة والثوابت، ويستدعي محرك القيم الموجود في
`linux/x86/runtime.burhan` داخل مجال ذاكرة خاص محدود لا يمكن لوحدات الواجهة القديمة الوصول إليه مباشرةً. تبقى الفروع والعداد
والاستدعاءات من عمل مفسر Wasm. لا يعاد بناء محلّل اللغة ولا محرك القيم.
يتحقق من مساواة خرج المُصدِر الأصلي بالبذرة المثبتة، ثم يترجم المترجم
بنفسه عبر جيلين ويقارن البايتات. يختبر أيضًا التنفيذ الفعلي ومجال العلامات
وتشخيص النص غير المغلق والوقود. لا يُتاح لهذا المسار الاختباري الوصول
إلى خدمات الملفات أو الحزم أو العمليات من الوحدة القديمة.

المشغّل العام `run-wasm` لا يزال مخصصًا للواجهة السيادية `burhan.syscall`. تتوفر خدمتا Unicode scalar `رمز_محرف` و`محرف_رمز` من جسر التنفيذ المشترك، بما يحتاجه مسار bootstrap إلى x86-64. لا تضيفان خدمة ملفات أو شبكة جديدة.
يُفحص النحو من خلال `verify-na7w-wasm-wire` الذي يقارن جميع جولات
مجموعة الحوار على x64 وWasm، ويختبر عدم التنفيذ قبل الموافقة.
أما مرجع Node التاريخي فقد أزيل من الشجرة الحالية؛ يبقى في سجل Git.
