# برهان | Burhan — حزم الإتاحة العامة (27 ديسمبر 2026)

تأهل الرأس [a90127aa](https://github.com/LeaderX404/Burhan/commit/a90127aa4d3b3d3a5326d3f5505348b9bbb50d62) ودمج فعليًا في [8e14fb09](https://github.com/LeaderX404/Burhan/commit/8e14fb0984df48016d5bd2893e599b1bf5708ef0)، وشجرة Git مطابقة. نجحت جميع بوابات الرأس المؤهل، بما فيها أجيال Wasm الكاملة، وإعادة بناء x86-64 من Wasm. بوابات ما بعد الدمج الآلية جارية على نفس الشجرة.

تحديث منظومة برهان، اللغة العربية ذاتية الاستضافة. حزمة البدء التشغيلية
تستهدف Linux x86-64، وتضم المترجم وأمثلة فعلية وملفات الرخص وأجزاء
من مكتبات الاستدلال والسير المعرفي. لقطة المصدر منفصلة، محفوظة من
الشجرة `f7dba5910c83bb3b2dc75980ee86c98b339fa2e8` (1233 مسارًا).

## جرّبها على Linux x86-64

نزّل [حزمة Linux x86-64](Burhan-Linux-x86_64.tar.gz) و[SHA256SUMS](SHA256SUMS) ثم نفّذ:

```sh
grep -F '  Burhan-Linux-x86_64.tar.gz' SHA256SUMS | sha256sum -c - &&
tar -xzf Burhan-Linux-x86_64.tar.gz &&
cd Burhan-Linux-x86_64 &&
sha256sum -c SHA256SUMS &&
cat > طبيعي.برهان <<'BURHAN' &&
اجعل سعر المنتج = 50
اجعل عدد المنتجات = 3
اطبع في سطر سعر المنتج * عدد المنتجات
BURHAN
./burhan طبيعي.برهان -o natural-demo && ./natural-demo
```

الناتج المتوقع: `150`. نختبر هذا المثال من الحزمة المستخرجة
فعليًا؛ يحتوي الأرشيف أيضًا على مثال البدء المرفق `مرحبا.برهان`،
ويطبع `13`. مثال القياس:
```sh
./burhan 'قياس.برهان' -o qiyas && ./qiyas < 'قياس.نص'
```
ينتج «النتيجة: سقراط فان» والبرهان المرقّم.
[حزمة المصدر الكاملة](Burhan-Source.tar.gz). تحقق من بصمتها قبل الاستخراج.

حزم [25 ديسمبر](https://github.com/LeaderX404/Burhan/tree/main/release-preview/2026-12-25-public) باقية كما هي للرجوع.

## دليل التأهيل
- [PR #125](https://github.com/LeaderX404/Burhan/pull/125)
- [Native x86](https://github.com/LeaderX404/Burhan/actions/runs/52147492601)
- [BIOS](https://github.com/LeaderX404/Burhan/actions/runs/52147492626)
- [Hardware](https://github.com/LeaderX404/Burhan/actions/runs/52147492580)
- [Sovereign verification](https://github.com/LeaderX404/Burhan/actions/runs/52147492589)

حزمة البدء ليست إصدارًا مؤهّلًا لكل نظام تشغيل؛ لا تأهيل Windows
أو WSL، ولا إثبات عتاد GPU/NPU فيزيائي. لا تتضمن معاينة الترجمة التزايدية
0.6 أو التجارب اللاحقة للعقود. المصادر والأدلة داخل لقطة المشروع،
مع إبقاء الإصدار السابق متاحًا.

**English:** A verified Linux x86-64 starter and exact source snapshot of
the merged integrated Burhan revision (8e14fb09), with all required checks
on its identical PR head successful. Verify the archive digest before extraction
and the package manifest afterward. The starter includes executable examples,
Arabic source support and local knowledge-workflow examples. This is not
a Windows/WSL release or a physical heterogeneous hardware qualification.
