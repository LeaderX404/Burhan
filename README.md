# برهان | Burhan

[English quick start](docs/GETTING_STARTED_EN.md) · [المساهمة / Contributing](CONTRIBUTING.md) · [حزم البداية / Starter downloads (repository)](release-preview/2026-12-23-arabic-tree/README.md)

**برهان لغة برمجة تبدأ من العربية.** اكتب أول برنامج بكلمات عربية، وترجمه على جهازك دون خدمة سحابية. البدء الموثّق لهذا الإطلاق هو **Linux x86‑64**؛ ولا يتطلب Rust أو Node. يمكن تجربة WSL على Windows x86‑64، لكن لم يُختبر على Windows فعلي في هذا التأهيل.

**Burhan is an Arabic-first, self-hosting programming language.** Start on Linux x86‑64 with an offline compiler and examples in Arabic. WebAssembly, BIOS and the other architectures have separate verification paths; this starter is not a support claim for them.

لغة برمجة عربية ذاتية الاستضافة، مع مترجمات أصلية لـLinux وWebAssembly ومسار BIOS مستقل ورسوم VGA.

**البداية على Linux x86‑64:** [دليل الحزمة المستقلة](docs/QUICKSTART_LINUX_X64.md). ينتجها `./tools/burhan release-linux-x64 /tmp/burhan-starter`، وتتحقق منها `./tools/burhan verify-release-linux-x64 /tmp/burhan-starter-proof`. لا يشمل هذا النطاق تأهيل Wasm أو BIOS.

**امتدادات الملفات العربية:** مصادر المستودع تعتمد `.برهان`؛ ويقبل المترجمان Linux x86‑64 وWasm السيادي `.برهان` للمصدر والاستيراد إلى جانب `.burhan`. جرّب [المثال المختلط](examples/امتداد/رئيسي.برهان). تستخدم حزمة البداية أيضًا `.نص` و`.فقرة` من مسودة [امتداد](https://github.com/LeaderX404/imtidad/blob/d551ba415304ff75bbabc0deae06a88f5bd4eae3979cc0bf75832f0e2dd79144/SPEC.md)، مع إبقاء الأسماء القديمة. لا يغيّر ذلك ملفات Git وCI والرخص، ولا يسجّل لغة جديدة في GitHub Linguist. راجع [سياسة الامتدادات العربية](docs/امتدادات.فقرة).

**الرؤية وخارطة الطريق:** [برهان — نحو لغة التواصل بين الإنسان والآلة](docs/HUMAN_MACHINE_LANGUAGE_ROADMAP.md). تحدد بنية العربية الطبيعية والعربية البرمجية، محرك الفهم الدلالي، الابتكارات، مراحل H-P0–H-P3، وبوابات القبول القابلة للقياس؛ مع التمييز بين القدرات القائمة والأهداف المستقبلية.

**P25:** [التأهيل الأصلي لـ x86/Stage-1 وبروتوكول BXM1](docs/P25_NATIVE_X86_ORACLE.md)، بعد [P24](docs/P24_NATIVE_TLS_ORACLE.md)، [P23](docs/P23_NATIVE_FLOAT_ORACLE.md)، [P22](docs/P22_NATIVE_PACKAGE_RV.md) و[P21](docs/P21_NATIVE_JS_RETIREMENT.md).

**شجرة الإصدار هذه لا تحتوي على ملفات Rust أو Cargo.** مسار البناء والتحقق الأصلي P10 على Linux/x86-64 مكتوب ببرهان ويعمل دون Shell أو Node، باستخدام نداءات Linux المباشرة. تبقى أدوات التنسيق والاختبارات السابقة مرجعًا للتغطية التي لم تُنقل بعد، ويتطلب تأهيل بعض الأهداف مشغّلًا مستقلًا. المسارات التجريبية التاريخية غير المكافئة متقاعدة وليست وظائف مدعومة؛ راجع [حدود التقاعد والمرجع المثبّت](docs/LEGACY_RUST_REFERENCE.md).

**مسار Linux x86-64 الأصلي:** المترجم والمشغّل مكتوبان ببرهان ويصدران ELF64 بلا libc أو LLVM. تولّد بذرة Wasm المترجم، ثم يعيد المترجم الأصلي توليد نفسه ومشغّله بايتًا لبايت. على Linux/x86-64:

```sh
./linux/x86_64/seed1 apps/qiyas.برهان -o /tmp/qiyas
./tools/burhan build /tmp/burhan-build
./tools/burhan verify /tmp/burhan-verify
```

[التدقيق والمقارنة التقنية مع SultanC](docs/P0_TECHNICAL_AUDIT.md) |
[عقد الأهداف](docs/HOSTED_TARGETS.md). هدف Linux/AArch64 مستضاف ذاتيًا تحت QEMU user: توليد أول بذرة من x86-64 ثم إعادة بناء جيلين متطابقين على ARM64؛ يعاد التحقق بـ `./tools/burhan verify-target arm64 /usr/bin/qemu-aarch64 /tmp/arm64-proof`. لم يُختبر عتاد ARM64 فعلي. لا يزال إقلاع BIOS/i386 منفصلًا عن هدف Linux، وليس نظام تشغيل عامًّا.


## P10 — مدير بناء واختبار أصلي

`tools/burhan` ملف ELF64 ثابت يولده برهان من `tools/native/*.برهان`؛
ليس سكربتًا ولا غلافًا لمفسر. يمكن توليده مجددًا من البذرة الأصلية والتحقق من
مطابقته. يولّد برنامج البناء أهداف i386 وAArch64 وRV32IMFD وRV32I وWasm
من مضيف x86-64 دون مشغّل JavaScript، ويتحقق من SHA-256 ببرهان.

```sh
./tools/burhan build-driver /tmp/burhan-driver
./tools/burhan cross wasm /tmp/burhan-wasm
./tools/burhan cross rv32i /tmp/burhan-rv32i
./tools/burhan build-bios-apps /tmp/burhan-bios-apps
./tools/burhan verify-stdlib
./tools/burhan stdlib-package /tmp/burhan-stdlib.tar.gz
./tools/burhan verify /tmp/burhan-qualification
```

يتطلب كل بناء مجلدًا جديدًا، ويفشل عند اختلاف أي مقارنة. لا يعادل إصدار ملف
متقاطع تشغيله على الهدف. راجع [بوابات P10 والحدود المتبقية](docs/P10_NATIVE_TOOLCHAIN.md)
للسياق التاريخي. اكتمل نقل أدوات JavaScript في [P30](docs/P30_JS_RETIREMENT.md)، مع إبقاء بوابات تأهيل الاستضافة والعتاد صريحة.

## TLS 1.3 الأصلي على Linux/x86-64

`استورد "برهان/tls"` يوفر ملف PSK-DHE/X25519 مع AES-128-GCM وSHA-256
المشترك مع P10. لا تعتمد التطبيقات على مكتبة تشفير خارجية. يتحقق هذا
الملف من المصافحة المتبادلة ويغلق عند رفض العلامة. **ليس HTTPS عامًا**
ولا نظام ثقة بالشهادات. راجع [العقد والحدود](packages/tls/README.md).

```sh
env -i PATH=/not-present ./tools/burhan verify-tls /tmp/burhan-tls
env -i PATH=/not-present ./tools/burhan verify-tls-openssl /usr/bin/openssl /tmp/burhan-tls-oracle
```

[مراجعة P5–P10 والبوابات المتبقية](docs/P5_P10_REVIEW.md).

## P11 — تشغيل WebAssembly ببرهان

يمكن تشغيل وحدات `wasm/sovereign` نفسها على Linux/x86-64، دون Node
أو مفسر Shell في المسار الجديد:

```sh
./tools/burhan run-wasm wasm/sovereign/seed1.wasm examples/wasm_hello.برهان /tmp/hello.wasm
./tools/burhan run-wasm /tmp/hello.wasm
./tools/burhan verify-wasm /tmp/burhan-wasm-tests
./tools/burhan verify-runtime wasm /tmp/burhan-runtime-tests
```

راجع [تنفيذ P11 والحدود المثبتة](docs/P11_NATIVE_WASM.md). المشغّل مخصص
لعقد Wasm السيادي وليس مشغّل WASI عامًا، وإعادة بناء أجيال Wasm كاملة
ما زالت تجريبية. تبقى المراجع القديمة إلى أن يثبت التكافؤ الكامل.

## أدوات Stage-1 الأصلية — بلا Rust

على Linux/x86-64، يستعمل المسار الجديد محاكي x86-32 مكتوبًا ببرهان ومترجمًا إلى نواة كلمات أصلية. يعيد استخدام البذرة ومولّد BIOS الموجودين، دون إعادة بناء محاكي RV32I.

```sh
./tools/burhan --run-stage1 examples/sovereign.برهان
./tools/burhan --self-host
./tools/burhan --emit-stage1 examples/sovereign.برهان /tmp/program.bin
./tools/burhan verify-stage1 /tmp/burhan-stage1
```

راجع [حالة النقل وحدود التكافؤ التاريخية](docs/P1_RUST_MIGRATION.md). يشغّل `./tools/burhan verify` بوابة P10 دون مفسر؛ وتبقى اختبارات المراجع المستقلة في `tests/` خارج سلسلة البناء؛ لا يوجد مسار Rust بديل.

## محاكي الأجهزة ومضيف Stage-1 الموسّع

توحّد مسارا P1 والأجهزة في [محرك واحد](x86/emulator/README.md)
يدعم VGA وIRQ1 وATA/PIO الافتراضي ويحافظ على عقد BXM1 السابق. يُبنى كملف ELF64 أصلي على Linux/x86-64
أو ELF32/i386 باستخدام البذرة السابقة. لا يُنفّذ تعليمات الضيف على المضيف.

```sh
./tools/burhan build-emulator /tmp/burhan-x86
./tools/burhan verify-stage1 /tmp/burhan-x86-tests
./tools/burhan bios-image examples/sovereign.برهان /tmp/burhan.img
```

يبني الأمر الأخير صورة Stage-1 أصلية بحجم 10 MiB مع VGA، وليس نظام
الأجهزة والصدفة القديم كاملًا. تقاعدت الأدوات التاريخية من الشجرة النشطة؛ انظر [حدود التكافؤ](docs/LEGACY_RUST_REFERENCE.md).
اختبار الإقلاع الحقيقي يتطلب QEMU مستقلًا.

تعمل خدمة `بايتات_التجميع()` الآن داخل تطبيقات Linux/x86-64 الأصلية،
باستخدام المحرك ذاته والبذرة المثبتة دون عملية Rust أو أداة خارجية.
راجع [تقدم P2 وحدوده](docs/P2_RUST_MIGRATION.md).

## حزم التطبيقات وBFS1 على Linux/x86-64

تنتج البذرة الأصلية حزم BRHAPP1 وتنفذها بلا المصدر ولا Rust أو Node.
تستخدم مقاطعة INT 31h داخل المحاكي الحالي ومشغّل القيم الموجود، مع
خدمة التجميع 57. يدعم BFS1 صورة بيانات عادية صريحة بحجم 10 MiB:

```sh
./linux/x86_64/seed1 --package apps/qiyas.برهان /tmp/qiyas.brh
printf 'كل إنسان فان\nسقراط إنسان\n' | ./linux/x86_64/seed1 --run-package /tmp/qiyas.brh
# لصورة بيانات جديدة فقط:
test ! -e /tmp/burhan-data.img && truncate -s 10485760 /tmp/burhan-data.img
./linux/x86_64/seed1 --package apps/daftar.برهان /tmp/daftar.brh
./linux/x86_64/seed1 --run-package /tmp/daftar.brh --bfs /tmp/burhan-data.img
```

راجع [P3 وحدود توافق الحزم](docs/P3_RUST_MIGRATION.md) و[بوابات الجاهزية للتشغيل](docs/OPERATIONAL_READINESS.md).

يدعم برهان أيضًا [مدير حزم مصدر محليًا](tools/حزم/README.md)، متميزًا عن
حزم التطبيقات الثنائية BRHAPP1.

## P4 — شبكة أصلية وواجهة أدوات موحّدة

```sh
tools/burhan --help
tools/burhan lower apps/qiyas.برهان
tools/burhan compile apps/qiyas.برهان /tmp/qiyas.brh
tools/burhan exec /tmp/qiyas.brh
tools/burhan verify-apps
tools/burhan pkg
```

يدعم `exec` و`run-guest` قرصًا مؤقتًا، أو `--disk IMAGE` بحفظ مشروط
بنجاح التطبيق. يبقى `run-package --bfs IMAGE` للصور الصريحة المباشرة.
الأمر `run` يشغّل ELF أصليًا، و`run SOURCE --disk IMAGE` يشغّل الحزمة
المقيدة. لا يحتاج المسار الأصلي إلى Node أو Rust. تتضمن البذرة أيضًا
[واجهات TCP وHTTP](packages/http/README.md) ووحدات JSON والإحصاء
والسجل والأخطاء. [تقرير P4 وحدود السيادة والشبكة](docs/P4_NATIVE_NETWORK_CLI.md).

## اكتب برنامجًا ببرهان

يشغّل أمر `run` تطبيقات طرفية يدعم مترجمها المكتوب ببرهان الدوال العودية والقوائم والقواميس والنصوص والحساب والوحدات. يقرأ المثال التالي أسماء الطلاب ودرجاتهم، ثم يستورد وحدة لحساب المتوسط والوسيط.

```sh
printf 'عمر،٨٥\nمها,40\n' | tools/burhan run examples/programs/grades.برهان
tools/burhan run examples/programs/ledger.برهان --disk store.bfs
tools/burhan verify-apps
```

راجع [دليل التطبيقات والأمثلة](docs/APPLICATIONS.md) لتشغيل ملفك وحفظ برنامج مترجم بامتداد `.brh` واستيراد الوحدات. يمكنك أيضًا تشغيل مصدر واحد في IDE بمتصفحك دون محاكي x86. ويمكن الآن [إنتاج حزمة BRHAPP1 وتشغيلها داخل BIOS بلغة برهان نفسها](bios/i386/apps/README.md#حزم-التطبيقات-الثنائية-brh-brhapp1)، دون المصدر عند التنفيذ.

## برامج Linux على x86-32

على Linux الداعم لـ i386، نفّذ من جذر المستودع في غياب ملف ناتج سابق.

```sh
printf 'اطبع_سطر "مرحبًا من برهان"\n' > foo.برهان
./seed1 foo.برهان
./foo.i386
```

يشير `./seed1` مباشرة إلى [بذرة Linux](linux/x86/seed1). يستطيع الملف التنفيذي وحده ترجمة برنامجك. استخدم `./seed1 --check foo.برهان` للفحص أو `./seed1 foo.برهان -o my-app` لاختيار الناتج. على نواة لا تشغّل i386 ضع `qemu-i386` قبل كل ملف تنفيذي.

كُتب [مشغّل القيم ونداءات النظام](linux/x86/runtime.برهان) ببرهان. يعيد الأمر التالي بناء المشغّل والمترجم لكلا الجيلين التاليين بدءًا من البذرة المثبّتة، ويقارن الملفات بايتًا ببايت. يحتاج إلى QEMU user أو نواة تدعم i386 مع اختيار `native` بدل مسار المحاكي.

```sh
./tools/burhan verify-target i386 /usr/bin/qemu-i386 /tmp/i386-proof
```

يشرح [دليل Linux/i386](docs/LINUX-X86.md) حدود الاستقلال وإعادة إنتاج الأجيال الثلاثة، ويتضمن مسارًا منفصلًا لأمثلة نداءات النظام الخام `open` و`read` و`write` و`exit`. تعمل البرامج بصلاحيات المستخدم.

## المكتبة القياسية

استورد `"برهان/نصوص"` أو `"برهان/جداول"` أو `"برهان/مال"` أو `"برهان/منطق"` من أي مشروع دون نسخ الملفات. تعرف على [الواجهات وحدودها](docs/STANDARD_LIBRARY.md).

## من الطلب العربي إلى برنامج برهان

جرّب [برنامج تقرير المبيعات الشهري ببرهان](apps/monthly_sales.برهان) من الطرفية؛ يقرأ البيانات دون تغيير الملف. راجع [أسس اللغة والنحو العربي](docs/ARABIC_LANGUAGE_FOUNDATIONS.md) لتشغيل المثال من الطرفية ومعرفة نطاق التجربة.

لتجربة جلسة لا تنفّذ قبل تأكيدك، راجع [حوار الإصلاح في na7w](docs/NA7W.md).

## برهان تُنفّذ برهان

أمر `tools/burhan logic` يشغّل محرك استدلال مكتوبًا ببرهان. راجع [خطة النقل والتكافؤ](docs/BURHAN_MIGRATION.md) لمعرفة ما خرج من تشغيل Rust وما زال يحتاج إلى المضيف.

## البنية الحالية

- `compiler.برهان`: مصدر مترجم Stage-1 الخام x86-32؛ بذرة بدء تاريخية مثبتة في `src/bin/bootstrap_compiler.bin` (ليست مصدر Rust).
- `apps/compiler.برهان`: واجهة لغة التطبيقات ومترجم الحزم؛ `linux/x86/runtime.برهان` مشغّل القيم المشترك.
- `linux/x86_64/` و`linux/x86/` و`linux/arm64/` و`riscv/rv32i/` و`riscv/rv32/` و`wasm/sovereign/`: الخلفيات ومسارات إعادة بناء المترجمات والمشغّلات.
- `bios/i386/`: إنشاء صورة BIOS، محمّل وVGA، ومترجم تطبيقات وBFS1؛ [ترخيص الخط](src/compiler/UNIFONT-NOTICE.txt) محفوظ.
- `x86/emulator/` و`riscv/emulator.برهان`: محاكيات التعليمات الأصلية المجرّبة، وليست محاكاة لكل أجهزة أو تعليمات المعمارية.
- `lib/` و`stdlib/` و`packages/` و`حزم/`: المكتبات والحزم.

لا تُعدّل نسب لغات GitHub اصطناعيًا. يحتاج احتساب امتداد `.برهان` إلى دعم GitHub Linguist الرسمي.

## التمهيد والترجمة

```sh
./tools/burhan bios-image compiler.برهان /tmp/compiler.img --compile
./tools/burhan --self-host
./tools/burhan bios-image examples/sovereign.برهان /tmp/sovereign.img --vga
```

تُترجم البذور مصادر برهان نفسها. لا تُنشأ البذرة الأولى الخام من العدم؛
تاريخ Stage-0 باقٍ في Git، أما المسار الحالي فيبدأ من بذرة مثبتة ويعيد إنتاجها.
لا يتطلب بناء وتشغيل البرنامج Cargo أو Rust. لا يعني ذلك استقلال نظام Linux أو QEMU أو محرك WebAssembly عن بيئته.

## نظام ملفات برهان BFS

المسار الأصلي في [bios/i386/apps/bfs.برهان](bios/i386/apps/bfs.برهان)
يدعم `احفظ` و`افتح` و`موجود` على قرص ATA/PIO ثانٍ. كما تدعم
حزم Linux/x86-64 قرصًا مستقلًا أو مؤقتًا. يحفظ BFS1 سجلات UTF-32LE
في قطاع 512 بايت، ويحسب LBA من 4096 + قيمة أبجد الاسم؛ يرفض
التصادمات والبيانات التالفة. لا يمثل نظام ملفات عامًا. راجع
[تفاصيل BIOS](bios/i386/apps/README.md) و[حزم Linux](docs/P3_RUST_MIGRATION.md).

## التشغيل المحلي

يبني مدير برهان الأصلي صورة Stage-1 ويتحقق من حجمها وتوقيعها، ثم يمررها إلى QEMU عبر معاملات صريحة دون Shell. يلزم توفير مسار QEMU محليًا.

```sh
./tools/burhan boot-demo examples/sovereign.برهان /tmp/burhan.img /usr/bin/qemu-system-i386
```

لبناء الصورة فقط:

```sh
./tools/burhan bios-image examples/sovereign.برهان /tmp/burhan.img --vga
```

## عرض الإقلاع الأصلي دون Docker

بعد تثبيت QEMU من مدير حزم نظامك، شغّل المسار الأصلي الذي يبني صورة جديدة
ويفتح VNC على الجهاز المحلي فقط، دون حاوية أو Shell داخل سلسلة البناء:

```sh
./tools/burhan boot-demo-default /tmp/burhan.img /usr/bin/qemu-system-i386
```

اتصل بعميل VNC على `127.0.0.1:5901`. هذا يستبدل وصف تشغيل Docker
بالمدير الموجود المكتوب ببرهان؛ لا يقوم بتثبيت النظام أو العزل بالحاويات.
لقطاع العرض التاريخي المستقل (512 بايت):

```sh
./tools/burhan run src/boot/boot.برهان /tmp/boot.bin
```

انتقل محرّر برهان إلى [مستودعه المستقل](https://github.com/LeaderX404/Burhan-IDE).
يمكن عرض رابطه من الطرفية باستخدام `./tools/burhan ide`؛ لم تعد هناك صفحة HTML في هذا المستودع.

## التحقق اليدوي

على Linux/x86-64، بوابة المضيف لا تحتاج Node أو Shell أو Rust أو C:

```sh
env -i PATH=/not-present ./tools/burhan verify /tmp/burhan-proof
env -i PATH=/not-present ./tools/burhan verify-runtime wasm /tmp/wasm-runtime
```

ولإثبات الاستضافة الذاتية عبر تشغيل المترجمات على معمارياتها، لا مجرد التوليد العابر:

```sh
./tools/burhan verify-target i386 /usr/bin/qemu-i386 /tmp/i386-proof
./tools/burhan verify-target rv32 /usr/bin/qemu-riscv32 /tmp/rv32-proof
./tools/burhan verify-target rv32i /usr/bin/qemu-riscv32 /tmp/rv32i-proof
./tools/burhan verify-target arm64 /usr/bin/qemu-aarch64 /tmp/arm64-proof
```

كل مجلد مخرجات يجب أن يكون جديدًا. يبقى QEMU برنامجًا خارجيًا للاختبار، وتبقى
اختبارات التوافق المستقلة في `tests/` (Node وOpenSSL وQEMU) منفصلة عن
أدوات الإصدار. لا يعني نقل المرجع حذف الاختبار أو استبدال oracle بمخرجات نفسه.
لإثبات أجيال Wasm باستخدام محرك مستقل، أو تجربة المفسر الأصلي الأبطأ، راجع [دليل الإغلاق](docs/P15_NATIVE_TOOLCHAIN.md) و[نتائج التأهيل](docs/SOVEREIGN_TARGETS.md).

راجع [P16 — بوابات الأمن الأصلية](docs/P16_NATIVE_SECURITY_GATES.md) لفحوص العزل وسلامة BIOS والتوقيعات وجرد المراجع المتبقية.

## التجميع العربي إلى بايتات

```sh
printf '%s\n' 'احمل 5 في المسجل_الأول' | tools/burhan run apps/asm.برهان
# B8 05 00 00 00 CD 20
```

لإخراج ملف ثنائي خام: `./tools/burhan --emit-stage1 SOURCE OUTPUT`.

## تطبيق الويب (WebAssembly أصلي)

الـ IDE في مستودع منفصل: [LeaderX404/Burhan-IDE](https://github.com/LeaderX404/Burhan-IDE).

يبقى مصدر المترجم وأدوات إعادة البناء والتحقق هنا؛ راجع [إثبات سلسلة بذور WASM](docs/WASM.md).

## مسارات الاستضافة المستقلة

راجع [إثبات الأهداف وحدود الاستقلال](docs/SOVEREIGN_TARGETS.md) لتشغيل Linux/i386 وLinux/RV32I وLinux/RV32IMFD وWebAssembly وإقلاع Stage-1 عبر BIOS دون Rust أو GCC في مسار التحقق الجديد.

دليل ترحيل شجرة المصادر: [امتداد](docs/IMTIDAD.md).

تعريف اللغة المقترح لـ GitHub Linguist: [ملفات التهيئة والتأهيل](integrations/linguist/README.md).
