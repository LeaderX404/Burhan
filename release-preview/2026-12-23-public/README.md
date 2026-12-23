# برهان | Burhan — حزم الإتاحة العامة

هذه حزم بدء **متاحة للعالم دون تسجيل الدخول**. ثُبّتت شجرة المصدر عند `1a247fb5654a4a39b0779571b2ee6fafae710369` (بعد #107)، مع تحديث توثيق الروابط وحالة المحرّر. وتتضمن تصحيح بوابات RV32I وOpenSSL المكتشف بعد الإتاحة العامة. تحتوي اللقطة على 591 مسارًا؛ لا تتضمن تاريخ Git أو أرشيفات المعاينة. تبقى [الحزمة السابقة](../2026-12-23-arabic-tree/README.md) سجلًا تاريخيًا.

- [تنزيل حزمة Linux x86-64](https://github.com/LeaderX404/Burhan/raw/refs/heads/main/release-preview/2026-12-23-public/Burhan-Linux-x86_64.tar.gz)
- [تنزيل المصدر والمكتبات](https://github.com/LeaderX404/Burhan/raw/refs/heads/main/release-preview/2026-12-23-public/Burhan-Source.tar.gz)
- [ملف بصمات SHA-256](https://github.com/LeaderX404/Burhan/raw/refs/heads/main/release-preview/2026-12-23-public/SHA256SUMS)

## البدء | Quick start

تحقق من بصمتي الأرشيفين قبل فكهما. بعد فك حزمة Linux داخل مجلد جديد:

```sh
sha256sum -c SHA256SUMS
./burhan 'مرحبا.برهان' -o hello
./hello
./burhan 'قياس.برهان' -o qiyas
./qiyas < 'قياس.نص'
```

يظهر `13` ثم `النتيجة: سقراط فان` وسطر البرهان. يعمل الاسمان السابقان `hello.burhan` و`qiyas.burhan` أيضًا. راجع `README.en.md` للدليل الإنجليزي.

## سجل التحقق العام — 23 ديسمبر 2026

- فتح صفحة المستودع وصفحة الحزم وتنزيل الحزمتين وملف البصمات عبر GitHub دون Cookie أو Authorization، واستنساخ المستودع دون بيانات اعتماد. تطابقت البصمات، ونجحت الأمثلة من حزمة Linux المنزلة.
- أعيد توليد حزمة Linux من الشجرة العامة بعد #107 مرتين؛ تطابقت مع الأرشيف المنزّل بايتًا ببايت. لذا لم تتغير بصمتها.
- نجحت `verify-release-linux-x64` و`verify-x64` وإعادة بناء مدير الأدوات من كل من أرشيف المصدر السابق والاستنساخ العام.
- تطابقت أجيال Linux x86-64 الثلاثة: `f35f71b8fcb29ff8908a5dad80ac323d0db5e39dfcee281314a5ff57b62d0255`.
- اجتاز الاستنساخ العام `verify-na7w` (158 حوارًا آليًا) و`verify-stdlib` وبوابة `verify-legacy-components` الخاصة بمكونات #107. تطابقت نتائج بناء مدير الأدوات مع الملف المثبت.
- أعيد توليد لقطة المصدر مرتين وتطابقت البايتات، ثم فُكت وطوبقت محتويات وصلاحيات 591 مسارًا والرابط الرمزي مع الشجرة المعدة للنشر.

- تحديث متابعة CI: أُعيد بناء مدير الأدوات بعد تصحيح ملف تعريف QEMU المتوافق مع 8.2/10.0 والتحقق من تنسيق OpenSSL 3.0/3.5. اجتاز محليًا 12 حالة تشغيل RV32I واختبارات OpenSSL المستقلة (3.5). تأهيل إصدارات الخوادم الأقدم يتوقف على نتيجة CI؛ حزمة البدء لم تتغير.

## نطاق الاعتماد

هذا تأهيل محلي لحزمة Linux x86-64 ولقطة المصدر، وليس إثباتًا لتشغيل WSL أو العتاد الفعلي أو إعادة بناء Wasm عبر المفسر الأصلي أو نجاح CI لجميع الأهداف. [محرّر برهان](../../docs/IDE.md) مشروع مستقل لم يُتح للعامة حتى تاريخ التحقق؛ تشغيل اللغة من الطرفية متاح.

**English:** The Linux x86-64 starter was downloaded and tested without authentication. It was reproduced byte-for-byte from the public source checkout. Compare the SHA-256 digests before extraction. The separate IDE and other targets have distinct availability and qualification gates.
