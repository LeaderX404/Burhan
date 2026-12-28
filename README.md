# برهان | Burhan

## التعريف السريع | Overview

**برهان: منظومة حوسبة متكاملة، لا مجرد لغة برمجة عربية.**

لغة عربية أصيلة ذاتية الاستضافة، ومترجمات ومشغّلات وأدوات بناء ومكتبات مكتوبة ببرهان؛ هدفها البرمجة الأصلية القابلة للتحقق، مع أدلة بناء قابلة لإعادة الإنتاج.

**Burhan is an Arabic-first, self-hosting programming language and computing ecosystem.** Write Arabic source, compile offline, and inspect reproducible build and execution proofs.

[English quick start](توثيق/بدء_بدء_إنجليزي.md) · [المساهمة / Contribute](CONTRIBUTING.md) · [الرؤية / Roadmap](توثيق/إنسان_آلة_لغة_خارطة_طريق.md)

## جرّبها في 30 ثانية | Try it in 30 seconds

نزّل [حزمة Linux x86-64](https://raw.githubusercontent.com/LeaderX404/Burhan/853d22a82bccd9208f220d027c05341ff5e19396/release-preview/2026-12-28-public/Burhan-Linux-x86_64.tar.gz) و[SHA256SUMS](https://raw.githubusercontent.com/LeaderX404/Burhan/853d22a82bccd9208f220d027c05341ff5e19396/release-preview/2026-12-28-public/SHA256SUMS) لإصدار 28 ديسمبر 2026، ثم نفّذ من مجلد التنزيل:

```sh
grep -F '  Burhan-Linux-x86_64.tar.gz' SHA256SUMS | sha256sum -c - &&
mkdir Burhan-Linux-x86_64 &&
tar -xzf Burhan-Linux-x86_64.tar.gz -C Burhan-Linux-x86_64 &&
cd Burhan-Linux-x86_64 &&
sha256sum -c SHA256SUMS &&
cat > طبيعي.برهان <<'BURHAN' &&
اجعل سعر المنتج = 50
اجعل عدد المنتجات = 3
اطبع في سطر سعر المنتج * عدد المنتجات
BURHAN
./burhan طبيعي.برهان -o natural-demo && ./natural-demo
```

**النتيجة / Output:** `150`

لا يلزم Rust أو Node أو اتصال بالشبكة **بعد التنزيل**. الحزمة مؤهلة على Linux x86-64؛ لم تُؤهّل على Windows/WSL. [المصدر الكامل](https://raw.githubusercontent.com/LeaderX404/Burhan/853d22a82bccd9208f220d027c05341ff5e19396/release-preview/2026-12-28-public/Burhan-Source.tar.gz) · [سجل التأهيل](https://github.com/LeaderX404/Burhan/tree/853d22a82bccd9208f220d027c05341ff5e19396/release-preview/2026-12-28-public) · [حزمة 27 ديسمبر السابقة](https://github.com/LeaderX404/Burhan/tree/5906952ed12f54f67afd09e5c8fdae9d2e30a194/release-preview/2026-12-27-public) · [حزمة 25 ديسمبر السابقة](release-preview/2026-12-25-public/README.md).

## المعمارية والقدرات | Architecture & capabilities

| المسار | القدرة وحدود الإثبات |
| --- | --- |
| Linux x86-64 | مترجم ELF64 ومشغّل أصلي، مع استضافة ذاتية وبصمات أجيال. |
| Linux i386 / AArch64 | توليد ELF ومسارات تحقق وتشغيل QEMU مستقلة. |
| RISC-V | RV32I وRV32IMFD؛ اختبارات تشغيل وأجيال منفصلة. |
| WebAssembly | مترجم ومفسّر ببرهان؛ مسارات توليد وتنفيذ واستضافة ذاتية. |
| BIOS i386 والمحاكيات | إقلاع VGA وA20 وBFS وحزم BRHAPP1؛ اختبارات QEMU ومُحاكٍ أصلي. |
| الذاكرة والنحو | ملكية واستعارات محدودة، استرداد المقابض والحمولة المؤقتة على x64، ونحو عربي طبيعي بحدود موثقة. |
| القيم المعرفية | النوعان `حكم` (أربع حالات) و`احتمال` (كسر دقيق)، مع الحسم الصريح والحراس النوعية؛ [مواصفة وخارطة البرمجة الوكيلة](توثيق/معرفية_وكيلة_خارطة.فقرة). |
| العتاد المتعدد | CPU ومحوّلات Vulkan/OpenVINO وتجارب الجدولة؛ التأهيل البرمجي لا يثبت GPU/NPU فيزيائيًا. |

هذه مسارات تأهيل محددة وليست ضمانًا لتكافؤ الميزات أو الجاهزية الإنتاجية العامة. [عقود الأهداف](توثيق/مستضاف_أهداف.md) · [أدلة الاستضافة](توثيق/سيادي_أهداف.md) · [بوابات CI](https://github.com/LeaderX404/Burhan/actions).

## منظومة برهان | Ecosystem

مشروعات مستقلة تُظهر تطبيق اللغة عمليًا، ولكل منها تأهيلها وإصدارها الخاص.

| المشروع | ما يقدّمه |
| --- | --- |
| **[Burhan-DB](https://github.com/LeaderX404/Burhan-DB)** · [الموقع](https://brhan.info/en/) | قاعدة بيانات معرفية تعيد الادعاء وحالته وبرهانه؛ معاينة تطويرية. |
| **[جذوة / Jadhwa](https://github.com/VALCRYPTIA/jadhwa)** | إطار تعلم عميق ومُوترات واشتقاق عكسي مكتوب ببرهان؛ 1.2.0 المستقر على CPU FP64. |
| [حَزْم](https://github.com/LeaderX404/Hazm) · [Burhan-Web](https://github.com/LeaderX404/Burhan-Web) · [LSP](https://github.com/LeaderX404/Burhan-LSP) · [التشخيص](https://github.com/LeaderX404/Burhan-Diagnostics) | إدارة حزم، إطار ويب، خادم لغة وتشخيص. |
| [امتداد](https://github.com/LeaderX404/imtidad) · [نَسيج](منظومة/نسيج/README.md) | معيار امتداد عربي مقترح وتنسيق اعتماديات المشاريع. |

## خريطة التوثيق | Documentation

| الموضوع | المراجع |
| --- | --- |
| اللغة والأمثلة والمكتبات | [المواصفة](توثيق/لغة_مواصفة_0.1.md) · [الأمثلة](أمثلة/) · [المكتبة القياسية](توثيق/قياسية_مكتبة.md) · [النحو الطبيعي](توثيق/نحو_افتراضي.md) |
| تصميم المترجم وأدوات البناء | [الاستضافة الذاتية](توثيق/ذاتي_استضافة.md) · [P10 والأدوات](توثيق/واجهة_تقنية_المترجم_والأدوات.md) |
| الأهداف وWasm | [الأهداف والدليل](توثيق/واجهة_تقنية_الأهداف_وواسم.md) · [المحرر](توثيق/محرر.md) |
| الذاكرة والتخزين وBIOS | [الملكية والذاكرة](توثيق/واجهة_تقنية_اللغة_والذاكرة.md) · [BIOS والمحاكاة](توثيق/واجهة_تقنية_بيوس_والتخزين.md) · [الاسترداد المؤقت](توثيق/استرداد_حمولة_مؤقتة.md) |
| الشبكة والأمن والعتاد | [TLS والشبكة](توثيق/واجهة_تقنية_الشبكة_والأمن.md) · [خارطة العتاد المتعدد](توثيق/عتاد_متعدد_خارطة.md) · [الحدود المؤجلة](توثيق/عتاد_متعدد_دين_تقني.md) |
| جميع المراحل والأدلة | [المرجع التاريخي المنظم](توثيق/مرجع_واجهة_المستودع_السابق.md) · [توثيق كامل](توثيق/) · [الأدلة](توثيق/أدلة/) |

[License / الرخصة](LICENSE) · [تقديم بلاغ تقني](https://github.com/LeaderX404/Burhan/issues)
