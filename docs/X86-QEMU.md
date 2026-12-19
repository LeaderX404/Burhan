# استضافة x86 على QEMU دون Rust

هذا مسار مستقل للتحقق من مترجم Stage-1 التجميعي، وليس بديلًا لتشغيل تطبيقات `.brh` أو اختبار VGA. يبدأ ببذرة x86 المثبّتة ويعيد ترجمة `compiler.burhan` في معالج QEMU x86. لا تستدعي الأداة Rust أو Cargo، ولا تبني صورة BIOS بواسطة `boot_sector.rs`.

## التشغيل

المتطلبات: Python 3، وQEMU System i386، وGNU binutils مع هدف i386. يمكن تحديد مسارات بديلة عبر `QEMU_SYSTEM_I386` و`X86_AS` و`X86_LD`.

```sh
python3 x86/self_host_qemu.py verify --output-dir /tmp/burhan-x86-proof
cmp /tmp/burhan-x86-proof/Seed-1.bin /tmp/burhan-x86-proof/Seed-2.bin
cmp /tmp/burhan-x86-proof/Seed-2.bin /tmp/burhan-x86-proof/Seed-3.bin
```

كل جيل 13,420 بايت، وبصمته:

```text
51579067576d3dac2bd56b26af93d371ac822bc6a1dcd02a6c8381090e321f9f
```

الجيل الأول نسخة من البذرة المثبّتة. تنتج البذرة الأولى الثانية، ثم تنتج الثانية الثالثة في تشغيل مستقل. إذا خالفت الثانية البذرة المثبّتة، يُوقف الاختبار قبل تشغيلها. يتحقق الفحص أيضًا من تعليمات طباعة UTF-8 المتوقعة لـ«سيادة» ومن رفض أمر عربي مجهول مع الإزاحة البايتية الصحيحة.

يمكن إنتاج تعليمات x86 الخام من مصدر Stage-1 آخر دون تشغيل الناتج:

```sh
python3 x86/self_host_qemu.py compile examples/sovereign.burhan /tmp/sovereign-x86.bin
```

## ما الذي يفعله المضيف؟

GNU assembler/linker يجمعان غلاف [Multiboot 1](https://courses.cs.washington.edu/courses/cse451/25wi/documentation/multiboot.pdf#page=9) صغيرًا ويضمان المصدر والبذرة كما هما. الغلاف لا يعرف قواعد برهان. ينسخ المصدر إلى `0x40000` وينهيه بـNUL، ثم يسلّم التحكم للبذرة. عند `INT 20h` يقرأ كتلة النتيجة من `0x1AF000` والبناء من `0x70000`، ويرسلهما عبر منفذ QEMU Debug Console. لا يوجد Linux ضيف أو شبكة. Python يتحقق من طول النتيجة وحالتها ويقارن الأجيال. يظل QEMU وGNU binutils أدوات مستقلة لازمة لهذه التجربة، ولا تُعاد صناعة Seed-1 من الصفر.

الفحص ضمن `sh run_tests.sh` عندما تكون هذه الأدوات متاحة. اختبار VGA وإقلاع BIOS القديم مستقل ويبقى كما هو.
