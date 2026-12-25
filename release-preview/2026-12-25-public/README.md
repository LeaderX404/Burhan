# برهان | Burhan — تحديث حزم الإتاحة العامة (25 ديسمبر 2026)

حزم بدء عربية عامة لنظام **Linux x86-64**. ثُبّت المصدر عند
[`8bec00e032e0de300a84bf8d23a7870c2d0b2a1f`](https://github.com/LeaderX404/Burhan/commit/8bec00e032e0de300a84bf8d23a7870c2d0b2a1f)
بعد #109؛ يتضمن هذا الإصدار تشخيص مخزن المصدر دون تنفيذه،
وقراءة الطرفية UTF-8 بطول بايتات دقيق. تبقى
[حزم 23 ديسمبر](../2026-12-23-public/README.md) محفوظة.

## التنزيل | Downloads

- [حزمة Linux x86-64](https://github.com/LeaderX404/Burhan/raw/refs/heads/main/release-preview/2026-12-25-public/Burhan-Linux-x86_64.tar.gz) — مترجم وأمثلة ورخص ودليل بالعربية والإنجليزية.
- [لقطة المصدر والمكتبات](https://github.com/LeaderX404/Burhan/raw/refs/heads/main/release-preview/2026-12-25-public/Burhan-Source.tar.gz) — 598 مسارًا مطابقًا للمصدر المثبت، منها رابط رمزي واحد، بدون تاريخ Git أو أرشيفات المعاينة.
- [SHA256SUMS](https://github.com/LeaderX404/Burhan/raw/refs/heads/main/release-preview/2026-12-25-public/SHA256SUMS) — بصمات الأرشيفين.

تحقق قبل فك الأرشيف. إذا نزّلت حزمة Linux فقط، نفّذ من مجلد التنزيل:

```sh
grep -F '  Burhan-Linux-x86_64.tar.gz' SHA256SUMS | sha256sum -c -
tar -xzf Burhan-Linux-x86_64.tar.gz
cd Burhan-Linux-x86_64
sha256sum -c SHA256SUMS
./burhan 'مرحبا.برهان' -o hello
./hello
./burhan 'قياس.برهان' -o qiyas
./qiyas < 'قياس.نص'
```

يظهر `13` ثم `النتيجة: سقراط فان` وسطر البرهان.
إذا نزّلت الأرشيفين معًا يمكنك استخدام `sha256sum -c SHA256SUMS`
قبل فكهما. للتحقق من المصدر وحده:
`grep -F '  Burhan-Source.tar.gz' SHA256SUMS | sha256sum -c -`.

## توافق الأدوات المستقلة

| المكوّن | إثبات التوافق |
|---|---|
| [Burhan-LSP 0.1.0-preview](https://github.com/LeaderX404/Burhan-LSP/tree/main/release-preview/0.1.0) | من الأرشيف العام المستقل: تشخيص مخزن عربي ورمز خارج BMP عند أعمدة UTF-16 12–13، وزواله بعد الإصلاح؛ لا تنفيذ للمصدر. |
| [حَزْم 0.2.1](https://github.com/LeaderX404/Hazm/tree/76ecfc556403e5b616c502f7568b0b5dc6407ab1) | بناء المدير بالمترجم، قفل وتثبيت حزمتين، ترجمة التطبيق وإخراج «مرحبًا من برهان»، ثم استعادة القفل ببايتات مطابقة. |

خادم اللغة يطلب مسارًا مطلقًا للمترجم `burhan` المستخرج:
`/absolute/path/burhan-lsp --stdio --compiler /absolute/path/burhan`.
لا تُضمّن هاتان الأداتان في حزمة البداية؛ تنزيلهما مستقل.

## أدلة التأهيل

- أرشيفان لكل حزمة من بناءين منفصلين متطابقان بايتًا ببايت.
- استخراج لقطة المصدر يطابق 598 مسارًا من Git، بما فيها الرابط الرمزي وأعلام التنفيذ.
- نجحت أمثلة حزمة البداية وملف بصماتها الداخلي، و`verify-release-linux-x64` من لقطة المصدر.
- أعادت `verify-x64` بناء الأجيال الأصلية الثلاثة المتطابقة:
  `9717e99cbc4d4c7ddec4c516ace066d7c6d986dd9ffc900d442b0b64d7fd09d2`.
- أعاد `build-driver` إنتاج مدير الأدوات المطابق:
  `a9af838daaca1457e2a413fb385f002ecb60402229ad2df9c3e06e37942ded28`.
- نجح تشخيص المخزن وقراءة الطرفية UTF-8 ورفض المدخل المبتور.
- نجحت اختبارات الأداتين في استخراجين نظيفين وببيئة PATH غير متاحة.
- [سجل البصمات والاختبارات](qualification.json).

هذه حزمة بدء لـLinux x86-64 فقط؛ لم نختبر Windows أو WSL فعليًا
في هذا التحديث، ولا تدّعي تأهيل استضافة Wasm أو BIOS والعتاد
الفعلي أو Studio. لا يتطلب تشغيل أمثلة الحزمة Rust أو Node أو اتصالًا
بالإنترنت.

**English:** This refresh packages the merged #109 compiler. It was tested
from clean extractions with the existing public Burhan-LSP 0.1.0 preview
and Hazm 0.2.1, and the source archive reproduces three identical native
x86-64 generations. Verify the archive digest before extraction, then the
internal manifest. The previous public starter remains available.
