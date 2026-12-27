# برهان | Burhan

**لغة برمجة تبدأ من العربية، ومنظومة حوسبة تُبنى ببرهان نفسها.**

**An Arabic-first, self-hosting programming language and computing ecosystem.** Write Arabic source, compile it locally, and inspect reproducible build and execution proofs. Our goal is to make safe, expressive native programming accessible without hiding engineering trade-offs.

[↓ حزمة البداية / Download](https://github.com/LeaderX404/Burhan/raw/refs/heads/main/release-preview/2026-12-25-public/Burhan-Linux-x86_64.tar.gz) · [English quick start](توثيق/بدء_بدء_إنجليزي.md) · [المساهمة / Contributing](CONTRIBUTING.md)

## جرّب برهان | Try Burhan

```text
اجعل مجموع = 6 + 7
اطبع_سطر مجموع
```

الناتج / Output: `13`

نزّل [حزمة Linux x86-64](release-preview/2026-12-25-public/README.md) المؤهلة بتاريخ 25 ديسمبر 2026، وطابق بصمة الأرشيف ثم فكّه. من داخل المجلد المستخرج، شغّل أمرًا واحدًا:

```sh
sha256sum -c SHA256SUMS && ./burhan 'مرحبا.برهان' -o hello && ./hello
```

No Rust, Node.js, or online service is needed to run the extracted starter. It is tested on Linux x86-64; Windows/WSL is not yet qualified. The starter is a pinned snapshot, not a claim that every newer feature in `main` is released. [التحقق قبل الاستخراج والتجارب الأخرى / Full download instructions](release-preview/2026-12-25-public/README.md).

## المعمارية | Architecture

| Target / الهدف | Verified route / مسار الإثبات |
| --- | --- |
| Linux x86-64 | Native ELF64, self-hosted compiler and runtime; public starter |
| Linux i386 | Native ELF32; generation proofs through QEMU user |
| RISC-V RV32I / RV32IMFD | Separate strict RV32I and RV32IMFD routes; actual target execution in QEMU |
| Linux AArch64 | Native ELF; generation proofs through QEMU user |
| WebAssembly | Sovereign compiler and Burhan interpreter; three-generation and Wasm→x64 proofs |
| BIOS i386 | Independent boot, VGA, BFS and BRHAPP1 tests under QEMU system |

These are scoped verification routes, not a guarantee of feature parity, physical hardware or production readiness. [عقود الأهداف](توثيق/مستضاف_أهداف.md) · [أدلة الاستضافة الذاتية](توثيق/سيادي_أهداف.md) · [CI evidence](https://github.com/LeaderX404/Burhan/pull/121).

## ما الذي يميّز برهان؟ | Why Burhan?

- العربية جزء أصيل من النحو، لا واجهة ترجمة. يدعم فرع التطوير الأسماء المركبة والاستيضاح عند الالتباس. [Natural grammar](توثيق/نحو_افتراضي.md).
- مترجم ومشغّل وأدوات بناء مكتوبة ببرهان؛ بصمات ومقارنات أجيال قابلة لإعادة التحقق. [Native toolchain](توثيق/مرحلة10_أصلي_سلسلة_أدوات.md).
- خارطة بحث وتنفيذ للذاكرة الآمنة، العقود الرياضية، الحوسبة الموزعة، العتاد المتعدد والترجمة التزايدية. [Objectives and proof boundaries](توثيق/خريطة_حسم_المقايضات.md). هذه أهداف متدرجة وليست ادعاء اكتمالها.
- [العقود والتحقق والتزامن](توثيق/تحقق_ذكاء_اصطناعي-وتزامن.md): استدلال محافظ على قيود صحيحة ومسارات التحكم، وبيئات تنفيذ مهام محدودة بحدود معلنة.
- [مرشح تركيب الإصدار](توثيق/أدلة/تركيب-الإصدار-20261227.md): نطاق الدمج، البصمات، وإعادة إنتاج البوابات. لا يحل هذا المرشح محل حزمة البداية المنشورة حتى اكتمال التأهيل.

## منظومة برهان | Ecosystem

مشروعات مستقلة، وليست حزمًا مضمّنة في تنزيل المترجم. لكل منها شروط تأهيل وإصدار خاص بها.

| Project | Purpose |
| --- | --- |
| [Burhan-DB](https://github.com/LeaderX404/Burhan-DB) | قاعدة بيانات معرفية مبرهَنة؛ development preview |
| [جذوة / Jadhwa](https://github.com/VALCRYPTIA/jadhwa) | إطار تعلم عميق ببرهان؛ CPU FP64 1.2.0، دون ادعاء مسرّعات مؤهلة |
| [حَزْم / Hazm](https://github.com/LeaderX404/Hazm) | مدير حزم المصدر المحلي؛ dependency locking |
| [Burhan-Web](https://github.com/LeaderX404/Burhan-Web) | إطار ويب أصلي تجريبي |
| [Burhan-LSP](https://github.com/LeaderX404/Burhan-LSP) | خادم اللغة وتشخيص المحرر |
| [Burhan-Diagnostics](https://github.com/LeaderX404/Burhan-Diagnostics) | مكتبة السجل والأخطاء |
| [امتداد / Imtidad](https://github.com/LeaderX404/imtidad) | مسودة معيار امتدادات عربية |
| [نَسيج / Nasij](منظومة/نسيج/README.md) | وصف الاعتماديات والتأهيل بين المشاريع |

## التوثيق والأدلة | Documentation

| اقرأ عن / Explore | الدليل / Guide |
| --- | --- |
| البرامج والمكتبات | [الأمثلة](توثيق/تطبيقات.md) · [المكتبة القياسية](توثيق/قياسية_مكتبة.md) |
| النحو الطبيعي والتفاعل | [قواعد النحو](توثيق/نحو_افتراضي.md) · [الحوار](توثيق/نحو.md) · [الامتدادات](توثيق/امتدادات.فقرة) |
| الذاكرة والعقود | [الذاكرة المبرهنة](توثيق/الذاكرة_المبرهنة.md) · [استرداد المقابض](توثيق/استرداد_ذاكرة_المقابض.md) · [ملكية حزم BIOS](توثيق/ملكية_حزم_بيوس.md) |
| التمهيد والتجميع | [أدوات البناء](توثيق/مرحلة10_أصلي_سلسلة_أدوات.md) · [Wasm](توثيق/مرحلة11_أصلي_واسم.md) · [المحاكي](إكس86/محاكي/README.md) |
| الشبكة والتخزين | [TCP/HTTP](حزم_مضمنة/نقل_النص/README.md) · [TLS محدود](حزم_مضمنة/أمن_النقل/README.md) · [BIOS/BFS](بيوس/إي386/تطبيقات/README.md) |
| العتاد المتعدد | [CPU ومحوّلات Vulkan/OpenVINO، وحدود الاختبار](حزم_مضمنة/عتاد/README.md) |
| التفاصيل التاريخية والأوامر | [مرجع الواجهة السابق](توثيق/مرجع_واجهة_المستودع_السابق.md) · [جميع ملفات التوثيق](توثيق/) |

## المشاركة | Contribute

نرحّب بالتجارب القابلة لإعادة الإنتاج، تقارير الأخطاء، والمراجعة التقنية. Please include the compiler revision, platform, minimal source, expected result and actual output.

[Contributing](CONTRIBUTING.md) · [Issues](https://github.com/LeaderX404/Burhan/issues) · [License](LICENSE)
