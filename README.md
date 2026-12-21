# برهان | Burhan

لغة برمجة عربية ذات مترجمات ذاتية الاستضافة ومسارات تشغيل أصلية على
Linux/i386 وLinux/RV32IMFD وWebAssembly وBIOS/i386. راجع
[الأدلة والنتائج وحدود الاستقلال](docs/SOVEREIGN_TARGETS.md).

## اكتب برنامجًا ببرهان

على Linux، من جذر المستودع وفي غياب ملف ناتج سابق:

```sh
printf 'اطبع_سطر "مرحبًا من برهان"\n' > foo.burhan
./seed1 foo.burhan
./foo.i386
```

على نظام لا يشغّل ELF32/i386 مباشرة، ضع `qemu-i386` قبل كل ملف تنفيذي.
يقرأ `seed1` المصدر ويترجمه إلى ELF؛ لا يستدعي Cargo أو رابطًا خارجيًا.
استعمل `./seed1 --check foo.burhan` للفحص أو `./seed1 foo.burhan -o my-app`
لاختيار الناتج. يتوفر [دليل Linux/i386](docs/LINUX-X86.md) للملفات ونداءات النظام
والمترجم والمشغّل المكتوبين ببرهان.

```sh
./seed1 apps/qiyas.burhan -o /tmp/qiyas
printf '%s\n' 'كل إنسان فان' 'سقراط إنسان' | /tmp/qiyas
```

استورد المكتبة القياسية بأسماء `برهان/نصوص` و`برهان/جداول` و`برهان/مال`
و`برهان/منطق`، وانظر [الواجهات](docs/STANDARD_LIBRARY.md).
راجع أيضًا [أسس النحو العربي](docs/ARABIC_LANGUAGE_FOUNDATIONS.md).

## محاكي x86 ومضيف Stage-1

يُبنى المحاكي الجديد ومضيف قراءة المصدر والتحقق والتجميع وتشغيل الحمولة
من مصادر برهان بواسطة بذرة Linux. يحتاج QEMU user أو Linux/i386
(`BURHAN_NATIVE_I386=1`) لتشغيل أدوات ELF32.

```sh
sh x86/emulator/build.sh /tmp/burhan-x86
qemu-i386 /tmp/burhan-x86/x86emu compile src/bin/bootstrap_compiler.bin compiler.burhan /tmp/seed2.bin
qemu-i386 /tmp/burhan-x86/x86emu compile /tmp/seed2.bin compiler.burhan /tmp/seed3.bin
cmp src/bin/bootstrap_compiler.bin /tmp/seed2.bin
cmp /tmp/seed2.bin /tmp/seed3.bin
qemu-i386 /tmp/burhan-x86/x86emu asm-text /tmp/seed3.bin examples/hello.burhan
```

يدعم [الدليل](x86/emulator/README.md) أيضًا التجميع الثنائي، فحص المصدر،
التنفيذ والتقاط حالة الذاكرة والسجلات وVGA وIRQ1 والقرص الافتراضي.
هذا محاكي حمولة x86، لا محاكي PC أو BIOS كامل، ولا يحل محل جميع خدمات
التطبيقات عالية المستوى القديمة.

## BIOS وإقلاع برهان

يبني `bios/i386/build.burhan` قطاعات الإقلاع ومحمّل protected mode،
ويُنفّذ المترجم الخام من ذاكرة الضيف. ينشئ السكربت صورة 10 MiB
(يوسّع ذيل الصورة ذات 1 MiB) ويُشغّل QEMU. لا يشترط Rust أو Cargo.
يحتاج Linux وQEMU user وQEMU system x86، ولا يثبّت برامج من تلقاء نفسه.
ينشئ ملفًا جديدًا ولا يستبدل صورة موجودة:

```sh
sh build_and_run.sh
# للبناء فقط بملف مختلف:
BURHAN_IMAGE=hello.img BURHAN_BUILD_ONLY=1 sh build_and_run.sh
# أو بناء مثال تختاره:
sh scripts/stage1_image.sh examples/hello.burhan my-hello.img --vga
qemu-system-i386 -drive format=raw,file=my-hello.img,if=ide,index=0 -boot c
```

رسم VGA Mode 13h بدقة 320×200 يستخدم الخط العربي GNU Unifont
([إشعار الخط](src/compiler/UNIFONT-NOTICE.txt)). اختُبر الرسم في QEMU
بمقارنة كل بايتات framebuffer، لا مجرد نجاح الإقلاع. لم نختبر عتادًا حقيقيًا.
لا يوجد UEFI أو AHCI.

للتطبيقات عالية المستوى داخل BIOS، راجع
[المترجم والمشغّل الأصليين وحزم BRHAPP1 وBFS](bios/i386/apps/README.md).
تتضمن هذه البيئة حفظًا دائمًا على قرص بيانات ATA/PIO منفصل، وصيغة
BFS1 المتوافقة مع السجل السابق، وإعادة تشغيل الحزم دون مصدرها.

## الأهداف الأخرى

- [Linux/RV32IMFD المستقل](docs/SOVEREIGN_TARGETS.md#linuxrv32imfd) يعيد بناء المشغّل والمترجم من برهان على RISC-V نفسه. ليس RV32I الصرف؛ يوجد [مسار RV32I مرجعي](docs/RISCV.md) بقالب C قديم.
- [WebAssembly المستقل](docs/SOVEREIGN_TARGETS.md#webassembly) يعيد بناء المشغّل والمترجم؛ يستورد خدمة بايتات وملفات فقط. ما يزال [المحرر الخارجي](https://github.com/LeaderX404/Burhan-IDE) يستخدم ABI أقدم؛ [دليل ذلك المسار](docs/WASM.md).

## التحقق

```sh
sh run_tests.sh
# أو كل مسار مستقلًا:
sh linux/x86/verify.sh
sh riscv/rv32/verify.sh
sh wasm/sovereign/verify.sh
node --test tests/bios_sovereign.test.mjs tests/bios_apps.test.mjs
node --test tests/x86_emulator.test.mjs
```

تتطلب الاختبارات Node وQEMU. يُبنَى المحاكي الجديد من المصدر أثناء الاختبار.
يمكن تشغيل اختبارات قالب RV32I القديم اختياريًا بـ `BURHAN_LEGACY_RV32=1`
مع أدواته الإضافية.

للتشغيل عبر Docker:

```sh
docker build -t burhan-os .
docker run --rm -it --network host burhan-os
```

على Linux مع دعم شبكة المضيف، اتصل بـ VNC على `127.0.0.1:5901`؛
يبقى VNC مربوطًا بالواجهة المحلية فقط (لا منفذ منشور أو استماع على جميع الواجهات).
تبني الحاوية صورة Stage-1 دون Rust. إذا لم يتوفر وضع شبكة المضيف، استخدم
البناء المحلي أو استخرج الصورة من الحاوية بدل فتح VNC للشبكة.
راجع [مرجع Rust التاريخي](docs/LEGACY_RUST_REFERENCE.md) لتشغيل أوامر
Cargo السابقة في شجرة منفصلة. لا يوجد Cargo.toml أو Cargo.lock في الفرع
النشط. تبقى ملفات Rust وC المرجعية حتى اكتمال البدائل والتكافؤ الوظيفي،
ولا نغيّر إحصاءات GitHub بشكل اصطناعي: تعريف امتداد `.burhan` في
Linguist يحتاج اعتماد اللغة في مشروع Linguist نفسه.
