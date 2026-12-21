# P12 — نتيجة التأهيل المحلي، 2026-12-21

البيئة Linux/x86-64، اختبارات loopback فقط. نقطة البداية main بعد
دمج #62: `af1addbafdbb568368a95bcefa1da7e73995d21c`.
شجرة الدمج طابقت شجرة الاختبار المحلية
`3dff91916eb8e1a0674adbfb3e8c3fb5fb037744`. لم تتغير Agent.md.

| الملف | SHA-256 |
|---|---|
| linux/x86_64/seed1 | `4b6140189883cd46d675d7f8b48b0eac7c4188df4b94551a1aebf26169fa8f40` |
| tools/burhan | `94e156f00e7e553ca71eb942326e75e92372fa5c049bd188da7c2d916ade7853` |
| wasm/runner/wasm-run | `62dfbeb827b6be2cc92a8d8d2c51c959e670c1de7853d7cde4f75191d571540f` |
| Agent.md (unchanged) | `17b800d95982da901ba46c73eac1eff4b126efef7e449baeea97ece07df4e119` |

## بوابات نجحت

- `node --test tests/na7w_coverage.test.mjs tests/native_retirement.test.mjs`:
  83/83 في #62، ثم 83/83 مجددًا على البذرة النهائية. CLI الأصلي
  نفذ corpus من 69 حالة مع فحوص المنطق والاسم البديل.
- `node --test tests/tls_native.test.mjs tests/dns_native.test.mjs tests/wasm_isolation.test.mjs tests/snapshot_native.test.mjs tests/approvals_native.test.mjs`:
  29/29، دون تخطيات: التشفير والتوافق مع OpenSSL، DNS، عزل
  قراءة/كتابة الملفات والوقود والإيقاف الخارجي، اللقطة الموثقة،
  وموافقات الأدوار الثلاثة. Node/OpenSSL أوراكل اختبار فقط.
- `env -i PATH=/not-present ./tools/burhan verify NEW_DIR`:
  ثلاثة أجيال مطابقة للمترجم والمدير، 4 أجيال Stage-1،
  اختبارات المكتبات والنحو والحزم وBFS وHTTP وTLS وملفات ELF،
  إصدار متقاطع i386/Wasm/RV32/RV32I وARM64 وصورة BIOS.
- `env -i PATH=/not-present ./tools/burhan verify-wasm NEW_DIR`:
  المشغّل مطابق بايتًا ببايت؛ تنفيذ hello/import ورفض الوحدات
  المشوهة والخرج الموجود وتطبيق قياس مع المكتبة المدمجة.
- `sh scripts/verify_p1.sh`: 42 ناجحًا و10 تخطيات في ثلاث مجموعات
  من 11 و16 و25، دون فشل؛ تخطيات مرتبطة بالأهداف غير المتاحة.
- قبل تقاعد `linux/x86_64/verify.sh` نجح المرجع القديم والبديل
  الأصلي `verify-x64` على بذرة وسيطة واحدة، وتطابقت كل الملفات
  العشرة والأجيال. أعيد اختبار البديل على البذرة النهائية في البوابة
  الأصلية الكاملة؛ يتحقق كذلك من stage1.hex.

## ما لا تثبته هذه النتائج

لا تشهد الاختبارات بأن TLS مكتبة PKIX عامة أو مدققة أمنيًا
بشكل مستقل. ولا تثبت أمان اللغات المضيفة كلها أو منع قنوات
جانبية أو مسح كل القيم المدارة. إثبات ARM64/BIOS هنا إصدار
متقاطع، لا تنفيذ أو إقلاع مستقل. تأهيل العتاد وحصة Actions
معلقان بطلب المالك إلى المنصة الخاصة؛ الخصوصية لم تتغير.
أدوات التحكم تثبت آليات جزئية مشروطة بمشرف مستقل، دون تفعيل
تحور أو تشغيل ذاتي أو سجل خارجي غير قابل للمحو أو تراجع آلي
لحالة وكيل حي.
