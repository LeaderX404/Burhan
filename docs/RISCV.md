# خلفية RISC-V في برهان

يترجم برهان لغة التطبيقات إلى **ELF32 Linux أصلي لتعليمات RV32I**. يقرأ المترجم الأصلي المصدر من stdin ويخرج ELF خامًا إلى stdout؛ لا يحتاج Rust أو Node أو WASM عند تشغيل البذرة المثبّتة.

## المسار

```text
مصدر برهان مربوط
 → apps/compiler.burhan (المحلّل المشترك، غير معدّل)
 → IR الخدمات والفروع والنداءات
 → riscv/compiler_riscv.burhan + encoder.burhan
 → تعليمات RV32I + سجلات ثوابت UTF-8
 → ELF32 مع runtime يربط الخدمات باستدعاءات Linux
```

الفروع والنداءات ومكدس عناوين الرجوع تعليمات RV32I أصلية، لا حلقات تفسير في الملف الناتج. خدمات القيم مستقلة عن الخفض: المضيف على WASM يوفّر `burhan.svc` بجافاسكربت، وملف RV32I يربط runtime مستقلًا مكتوبًا بـ C وAssembly بلا libc، مع `libgcc` للحساب المساعد. يعمل العتاد على سجلات 32-بت؛ الأعداد الصحيحة في لغة التطبيقات موقعة 64-بت مثل WASM، وتُنفَّذ في runtime، لا كسجل RV32 مفرد. النصوص الثابتة تحفظ كبيانات UTF-8. الدوال بمعاملات، العودية، `إن/وإلا/نهاية`، `طالما/نهاية`، المقارنات، القوائم والقواميس متاحة.

- قراءة `اقرأ()` و`اقرأ_الكل()` تعمل من stdin في تشغيل Linux/QEMU؛ يمكن تعريف `اقرأ_سطر()` كغلاف على `اقرأ()`. مشغّل محاكي برهان يأخذ المدخل عبر pipe أو إعادة توجيه قبل التشغيل، لا عبر طرفية حية.
- **لا BFS، ولا خدمات الملفات، ولا حزم `.brh`، ولا تجميع x86.** ربط الوحدات الثابتة `برهان/نصوص`، `جداول`، `مال`، `منطق` متاح من أداة الربط قبل تمرير المصدر إلى البذرة؛ البذرة لا تفتح ملفات الوحدات. دعم تصنيف الحروف يغطي العربية ومجموعات شائعة، لا جميع محارف Unicode، وعرض الكسور العشرية ليس مضمون التطابق حرفيًا مع WASM لكل قيم IEEE-754.
- يعرّف [معيار RV32I](https://docs.riscv.org/reference/isa/unpriv/rv32) ترميز التعليمات و`ECALL`. هنا خدمات Linux هي read=63 وwrite=64 وexit=93. على الرقاقة يلزم مضيف أو معالج مصائد يربط هذه الخدمات مثلًا بـ UART؛ ELF Linux ليس صورة إقلاع للعتاد.

## التحقق من البذرة المثبّتة

يحمل المستودع `riscv/compiler.riscv` بوصفه Seed-1. يستخدم التحقق المباشر Node.js و`qemu-riscv32` (أو المسار المعطى في `QEMU_RISCV32`).

```sh
node riscv/verify.mjs
mkdir -p /tmp/burhan-rv
node riscv/build.mjs linked /tmp/burhan-rv/compiler.burhan
node riscv/verify.mjs riscv/compiler.riscv /tmp/burhan-rv/compiler.burhan /tmp/burhan-rv
sha256sum riscv/compiler.riscv /tmp/burhan-rv/Seed-*.riscv
```

في الاستدعاء بلا معاملات يُستخدم المصدر المربوط من الشجرة الحالية والبذرة المثبّتة. كل جيل يقرأ المصدر من stdin ويخرج ELF خامًا إلى stdout، ناسخًا قالب التشغيل من صورته. يتطلب التحقق تطابق الثلاثة بايتًا ببايت ويشغّل برنامجين مختلفين ترجمهما الجيل الثالث. أُزيل بناء Seed-1 من الصفر؛ لا يعمل Rust/x86 أو مُغلّف Python في هذه السلسلة.

```text
Seed-1 = Seed-2 = Seed-3 (192827 bytes)
aba2feec400585085f6a6ebdf1a4b3a996c1833cd1724927b40d9a664480b20d
```

بناء قالب runtime للاختبارات التطويرية مسار منفصل؛ يحتاج `riscv64-unknown-elf-gcc` و`binutils` مع `rv32i/ilp32` من `libgcc`، وPython 3. القالب ليس بذرة ولا يعيد هذا المسار إنشاء Seed-1.

## تشغيل التطبيقات والتحقق

```sh
mkdir -p /tmp/burhan-rv
sh riscv/native/build-runtime.sh /tmp/burhan-rv/runtime.bin
python3 riscv/native/pack.py template /tmp/burhan-rv/runtime.bin /tmp/burhan-rv/template.bin
node riscv/build.mjs compile apps/qiyas.burhan /tmp/burhan-rv/template.bin /tmp/burhan-rv/qiyas.riscv
printf '%s\n' 'كل إنسان فان' 'سقراط إنسان' | qemu-riscv32 /tmp/burhan-rv/qiyas.riscv
printf '%s\n' 'كل إنسان فان' 'سقراط إنسان' | node riscv/run.mjs /tmp/burhan-rv/qiyas.riscv
node riscv/build.mjs compile apps/muadalat.burhan /tmp/burhan-rv/template.bin /tmp/burhan-rv/muadalat.riscv
printf '%s\n' '2س + 3 = 7' | qemu-riscv32 /tmp/burhan-rv/muadalat.riscv
sh run_tests.sh
```

يختبر كلٌّ من QEMU والوضع الافتراضي لمحاكي برهان تعليمات التطبيق وruntime المكتوب بـ C معًا. يدعم المحاكي المقاطع القابلة للتحميل وذاكرة BSS متفرّقة ومكدّسًا للضيف، ويحد التنفيذ بمليوني تعليمة و512 KiB لكلّ من الصورة والدخل وكل قناة خرج. في خيار `--accelerated-svc` ينفّذ شيفرة التطبيق الأصلية لكنه يدير خدمات القيم ببرهان عند عنوان ABI المتفق عليه، بدل تفسير كل تعليمة من runtime المكتوب بـ C. هذا المسار لا يدخل في إثبات الاستضافة الذاتية. اختبارات قياس والمعادلات تقارن خرج WASM بمحاكي برهان في الوضع الافتراضي من دون تسريع، وتضيف QEMU عند توفره. إن غابت أدوات بناء RV32I، يُتخطّى بناء التطبيقات الأصلية في الاختبار وتبقى اختبارات المرمّز والمولّد وتوافق المحاكي. يمكن تعيين `BURHAN_RV_TEMPLATE` إلى قالب مبني مسبقًا بدل الأدوات و`QEMU_RISCV32` إلى مسار QEMU غير الافتراضي.

للترجمة مباشرةً بالبذرة المثبّتة بدل المولّد المستضاف، اربط الوحدات مسبقًا ثم مرّر الملف النصي الكامل إلى البذرة:

```sh
node --input-type=module -e '
  import { readFile } from "node:fs/promises";
  import { linkProgram } from "./riscv/link.mjs";
  process.stdout.write(await linkProgram(await readFile(process.argv[1], "utf8")));
' apps/qiyas.burhan > /tmp/burhan-rv/qiyas.linked.burhan
qemu-riscv32 riscv/compiler.riscv < /tmp/burhan-rv/qiyas.linked.burhan > /tmp/burhan-rv/qiyas.riscv
chmod +x /tmp/burhan-rv/qiyas.riscv
```

إثبات `hello.riscv` القديم بقي صالحًا دون بناء runtime:
```sh
node riscv/build.mjs riscv/hello.burhan /tmp/hello.riscv
node riscv/run.mjs /tmp/hello.riscv
```

لإخراج UART دون Linux في نموذج محدود، راجع [إثبات اللوحة الافتراضية QEMU virt](RISCV-VIRT.md).
