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

## الخلفية القديمة والمرجع المستقل

لم يتغير `compiler.burhan` أو `bootstrap_compiler.bin`: الملف الجذري مخصّص لتجميع المرحلة الأولى وتعليماتها المرتبطة بـx86. مصدر مترجم WASM يتكون من **نفس محلّل التطبيقات** `apps/compiler.burhan` الذي يستخدمه مسار x86 للتطبيقات، مع مُصدِر `wasm/compiler_wasm.burhan` بدل مخرج التجميع النصّي النهائي. يجمعهما `tests/reference/wasm/build.mjs` عبر استبدال نقطة الإخراج فقط. ليست هناك نسخة ثانية من محلّل العربية.

1. `node tests/reference/wasm/build.mjs bootstrap`: مرجع تاريخي مستقل: تنفّذ بذرة x86 المكتوبة ببرهان المُصدِر ثم يغلّف مرجع Node البايتات والثوابت. ينتج `wasm/compiler.wasm` (المترجم القديم، لا البذرة السيادية). لا يستخدم Rust.
2. `node tests/reference/wasm/build.mjs verify /tmp/burhan-wasm`: الجيل الأول يترجم المصدر المربوط للمترجم ويكتب `compiler_wasm_2.wasm`، والثاني يكتب `compiler_wasm_3.wasm`. يقارن الاختبار الملفين والجيل الأول بالكامل. لا يشغّل Cargo أو محاكي x86.
3. `./tools/burhan run-wasm wasm/sovereign/seed1.wasm examples/wasm_hello.burhan /tmp/hello.wasm`: ترجمة مربوطة بواجهة تشغيل برهان `burhan.svc`. هذه الواجهة مختلفة عن `env.print` في العرض التاريخي.

يولّد مُصدِر برهان وحدات وفق [مواصفة WebAssembly الثنائية](https://webassembly.github.io/spec/core/binary/modules.html): الفروع أصلية عبر `br_table`، واستدعاء الدوال والرجوع تعليمات WASM أصلية، لا فكّ تعليمات x86. مضيف البناء المضمّن في `tests/reference/wasm/build.mjs` يوفّر القيم والنصوص والطباعة وحدود التنفيذ للخدمات؛ لا يترجم الشيفرة ولا يحاكي المعالج. تنتج البذرة بايتات الأقسام بصيغة hex مع ثوابتها النصية، ويحوّل مضيف الملفات صيغة النقل إلى ملف ثنائي ويرفق قسم `burhan.constants`؛ لا يختار تعليمات أو فروعًا.

يدعم مسار التطبيق الطباعة و`اجعل` والأعداد الصحيحة (بما فيها مجال i32) و`إن` و`طالما` والمقارنات والدوال. للقفز الصريح اكتب `اقفز إلى اسم` و`اسم:` في سطر مستقل في نفس نطاق الدالة، أو في المستوى الأعلى. تخزين القيم يستخدم واجهة التطبيق المشتركة، وليس كل متغير مخزنًا كـ i32 محلي في WASM. لا يدعم المشغّل الجديد BFS أو خدمة تجميع x86.

التحقق: `node --test tests/wasm_backend.test.mjs` و`./tools/burhan verify /tmp/burhan-proof`.

واجهة المتصفح ومضيفها المنفصلان في [LeaderX404/Burhan-IDE](https://github.com/LeaderX404/Burhan-IDE). ملفّا المترجم هنا (`compiler_wasm.burhan` و`compiler.wasm`) ضروريان للبناء والتحقق دون استيراد أي ملف من مستودع الواجهة.
