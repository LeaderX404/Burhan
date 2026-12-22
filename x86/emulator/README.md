# محاكي x86-32 ومضيف Stage-1 ببرهان

هذا المسار يزيل اعتماد تنفيذ الحمولة الخام ومضيف Stage-1 على Cargo/Rust،
مع الحفاظ على بذرة Stage-1 المثبتة. لا ينفّذ تعليمات الضيف مباشرة على المعالج
المضيف: يفك ترميزها ويعدّل سجلات وذاكرة افتراضية في برهان.

## البناء

```sh
./tools/burhan build-emulator /tmp/burhan-x86
```

على Linux/x86-64 يمكن استخدام `./tools/burhan build-emulator /tmp/burhan-x64` وتشغيل `x86emu` مباشرة بلا QEMU user.
أما مسار ELF32 فيتطلب بذرة Linux الموجودة في المستودع وQEMU user (أو ضبط
`BURHAN_NATIVE_I386=1` على Linux الذي يدعم i386). ينشئ المجلد الجديد
ولا يستعمل مترجمًا أو مجمّعًا أو رابطًا خارجيًا. Shell يمرر المصادر والبايتات.
`link.burhan` يربط نواة الكلمات الخام الموجودة، ويضيف عمليات بتية عامة؛
`machine.burhan` يفك ترميز تعليمات الضيف؛ `devices.burhan` ينفّذ الأجهزة
الافتراضية؛ `host.burhan` يقرأ الملف وينقل البيانات إلى الضيف ويتحقق من
الخرج عبر `brh1.burhan`؛ `wrap.burhan` يولّد ترويسة ELF32 مستقلة؛ يستخدم هدف x64 رابط ELF64 الموجود في P1 وطبقة نداءات نظام صغيرة في `system_x64.burhan`. جميعها مصادر برهان.

## تشغيل

```sh
e=/tmp/burhan-x86/x86emu
seed=src/bin/bootstrap_compiler.bin
qemu-i386 "$e" compile "$seed" compiler.burhan /tmp/seed2.bin
qemu-i386 "$e" compile /tmp/seed2.bin compiler.burhan /tmp/seed3.bin
cmp "$seed" /tmp/seed2.bin
cmp /tmp/seed2.bin /tmp/seed3.bin
sha256sum "$seed" /tmp/seed2.bin /tmp/seed3.bin
qemu-i386 "$e" compile /tmp/seed3.bin examples/sovereign.burhan /tmp/sovereign.bin
qemu-i386 "$e" run /tmp/sovereign.bin
qemu-i386 "$e" asm "$seed" examples/hello.burhan > /tmp/hello.bin
qemu-i386 "$e" asm-text "$seed" examples/hello.burhan
qemu-i386 "$e" check "$seed" examples/hello.burhan
```

كل جيل خام حجمه 13420 بايت، وبصمته المثبتة:
`51579067576d3dac2bd56b26af93d371ac822bc6a1dcd02a6c8381090e321f9f`.
يقرأ المضيف المصدر UTF-8 (حتى 196607 بايت، دون NUL)، ويضيف فاصل
سطر عند اللزوم إن اتسع ضمن الحد، ثم يشغّل **البذرة التي قدمها المستعمل**
ويتحقق من BRH1 وحالة الخطأ والطول وEDI ونهاية INT 20h. الملفات
المترجمة بـ `compile` حمولات x86 خام، وليست ELF. لا يستبدل المضيف
ملفًا موجودًا. ينقل `asm` البايتات الأصلية إلى stdout، ويعرضها
`asm-text` بالست عشري.

## واجهة BXM1 والخدمة 57

تشغيل `x86emu` دون معاملات يقرأ إطار P1 الثنائي من stdin ويكتب
BXM1 إلى stdout، كما في بوابة `tools/burhan verify-stage1`. لا توجد نواة CPU ثانية.
خدمة `بايتات_التجميع()` في Linux/x86-64 تستعمل آلة المحاكي ومدقق BRH1
نفسيهما، عبر طفل بذاكرة خاصة وقناة ثنائية محدودة؛ لا تستدعي CLI.

## حالة المحاكي

```text
x86emu run PAYLOAD [SOURCE]
x86emu state PAYLOAD [SOURCE|-] [LIMIT] [SCAN|-] [DISK]
```

يبدأ الضيف عند 0x100000 وRAM صفرية بحجم 2 MiB، ويمكن نقل مصدر UTF-8
إلى 0x40000. وضع state يكتب بنية ثنائية little-endian:
8 بايت `X86EMU1!`، ثم 33 كلمة حالة (السجلات الثمانية بترتيب x86 أولًا،
ثم EIP والأعلام وحقول توقف وحالة الأجهزة)، ثم كلمة تحدد وجود القرص،
ثم 2097152 بايت RAM، ثم خرج الطرفية، ثم 10485760 بايت القرص إن طُلب.
يمكن تمرير ملف رموز Set-1 لحقن IRQ1 وملف صورة IDE افتراضية حجمه 10 MiB بالضبط.
تُنسخ حالة القرص إلى stdout في snapshot ولا تُكتب إلى الأصل. تستخدم
الاختبارات هذا العقد لفحص البايتات في VGA والقرص والسجلات والأعلام.

## حدود التكافؤ

- يدعم المحرك المجموعة المستخدمة في Stage-1 وحمولات النواة الخام
  المختبرة: ALU والقفزات والمكدس والنداءات، ModRM/SIB، المقاطع النصية،
  IN/OUT وATA/PIO وIRQ1 وإخراج INT 30h وتوقف INT 20h.
  ليس محاكي PC كاملًا (لا BIOS، لا real mode، لا توقيت عتاد دقيق).
- لا يدعم جميع تعليمات x86 أو حالات الأجهزة؛ تُختبر حدود الذاكرة
  والميزانية، لكن لا يُقدّم المحرك كصندوق عزل أمني عام.
- يعمل موزع INT 31h لحزم BRHAPP1 في مشغّل Linux/x86-64 فقط
  ([P3](../../docs/P3_RUST_MIGRATION.md))؛ لا يتيح المضيف الخام هذه المقاطعة. خدمة
  `بايتات_التجميع()` (57) متاحة الآن داخل تطبيقات Linux/x86-64 الأصلية،
  بما فيها `apps/asm.burhan`؛ لم تُنقل إلى كل الأهداف الأخرى.
- لا تُنفّذ الحزم BRHN المشفّرة أو INT 99h. حزم BRHAPP1 تعمل في
  [BIOS التطبيقات](../../bios/i386/apps/README.md) ومشغّل Linux/x86-64.
- اختبارات التكافؤ الحالية تقارن بذورًا مثبتة ومخرجات QEMU المستقلة
  وحالات تعليمات دقيقة، ولا تدّعي اجتياز كل اختبارات محاكي Rust القديم.
  يبقى [المرجع التاريخي](../../docs/LEGACY_RUST_REFERENCE.md) متاحًا.

على x86-64 شغّل `./tools/burhan verify-stage1 /tmp/stage1-proof` في مجلد إثبات جديد لإعادة الإثبات الأصلي، بما فيه بروتوكول BXM1 وبناء صورة BIOS. للمقارنة المستقلة الفعلية مع BIOS شغّل `./tools/burhan verify-bios-stage1 /usr/bin/qemu-system-i386 /tmp/bios-stage1-proof` باستخدام QEMU؛ لا يحل بناء الصورة وحده محل الإقلاع. يبقى اختبار إنتاج WASM التاريخي في مرجع WASM حتى تأهيل البديل الأصلي الكامل.

## CLI الأصلي على Linux/x86-64

يستخدم `./tools/burhan` محاكي برهان القائم مباشرة (لا Node ولا Shell):

```sh
./tools/burhan --run-stage1 examples/sovereign.burhan
./tools/burhan --self-host /tmp/stage1.bin
./tools/burhan verify-stage1 /tmp/stage1-qualification
```

تقاعد مدخل JavaScript التاريخي في P25؛ تُشغّل هذه الأوامر مباشرة عبر `tools/burhan`؛
تبقى دوال النقل BXM1 كمقارن مرجعي في الاختبارات. حالة الخرج النصي
التشخيصي تتبع CLI الأصلي، لا نسخة Node السابقة.
