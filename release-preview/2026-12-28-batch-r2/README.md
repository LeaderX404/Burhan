# برهان | دفعة — المراجعة الثانية (0.7-preview)

هذه حزمة مستقلة محدودة من شجرة الدمج الفعلي [#161](https://github.com/LeaderX404/Burhan/pull/161) عند الالتزام `3c70f5348842c7d720c8d7b4ccbe5c1f0b81e3ab` والشجرة `568da5189f83ca35b808a6cd3aa6705c181bf8ff`.

تضيف المراجعة القسمة الصحيحة والباقي على معامل ثابت موجب معياري بين 1 و2147483647 في الدوال الأحادية ضمن القالب المحدود. الصفر أو السالب أو تجاوز الحد يرفض دون نشر ELF؛ تغيير العامل يتطلب بناءً باردًا. لا تدعم هذه الحزمة المقسوم عليه المتغير أو الثوابت الموقعة التي لم تُدمج بعد.

## التنزيل والتشغيل

نزّل الأرشيف وملف SHA256SUMS المطابق إلى مجلد تنزيل جديد على Linux x86-64. لا تشغّل الأداة بامتيازات مرتفعة.

```sh
sha256sum -c SHA256SUMS &&
mkdir Burhan-Batch-r2 &&
tar -xzf Burhan-Bounded-Batch-Linux-x86_64.tar.gz -C Burhan-Batch-r2 &&
cd Burhan-Batch-r2 &&
sha256sum -c SHA256SUMS &&
W=$(sha256sum عامل | cut -d' ' -f1) &&
R=$(sha256sum تشغيل.hex | cut -d' ' -f1) &&
./دفعة ./عامل "$W" ./تشغيل.hex "$R" ./أمثلة/قسمة_أصل.برهان ./أصل.x64 ./أمثلة/قسمة_تعديل.برهان ./تعديل.x64 ./أمثلة/قسمة_عامل.برهان ./عامل.x64 &&
./أصل.x64 && ./تعديل.x64 && ./عامل.x64
```

الخرج الفعلي: 5، 10، 6. احتفظ بأسماء مخرجات جديدة. راجع README داخل الحزمة لحدود القالب والنشر الحصري لكل ملف، وليس معاملة نشر ذرية لجميع الدفعة.

## دليل التأهيل

- [#161: الدفعة التزايدية](https://github.com/LeaderX404/Burhan/actions/runs/52222834650)، [الأدوات الأصلية](https://github.com/LeaderX404/Burhan/actions/runs/52222834685)، [BIOS](https://github.com/LeaderX404/Burhan/actions/runs/52222834754)، [المسارات السيادية](https://github.com/LeaderX404/Burhan/actions/runs/52222834713): نجحت على رأس الدمج المحدد.
- [الدفعة على main بعد الدمج](https://github.com/LeaderX404/Burhan/actions/runs/52240705057): نجحت، كما نجح اختبار محلي مستقل من 700 دالة على الشجرة المدمجة.
- نسختان حتميتان من التصدير، ومثال القسمة والباقي في مسار يحوي مسافات: تطابق ELF الأصلي لكل حالة والاستعادة، ورفض أربعة مدخلات غير صالحة دون ملفات تنفيذية، واستمرار المثال السابق 28.
- أساس الحزمة من التصدير الأصلي دون تعديل العامل والمشرف أو تمثيل التشغيل؛ أضيفت أمثلة من نفس شجرة الدمج وشرح المراجعة وبصمات مطابقة.

الحزمة **اختيارية ومنفصلة** عن مترجم برهان العام. لا تأهيل Windows/WSL ولا ادعاء ترجمة تزايدية عامة أو سرعة ثابتة.

### English

A qualified, narrow Linux x86-64 batch preview from merged #161. It adds canonical positive-literal integer quotient and remainder in the unary grammar. All four integration-head workflows passed and the post-merge batch workflow passed. Signed and dynamic divisors are not included. Verify both manifests; the standalone batch tool is not the general compiler.
