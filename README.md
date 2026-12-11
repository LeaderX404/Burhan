# برهان | Burhan

مترجم ووقت تشغيل تجريبي للغة برمجة عربية، مبنيان على Rust.

## مسار الترجمة والتنفيذ

`Lexer -> Parser -> Semantic Analyzer -> Root-Based IR -> Virtual Machine`

محرك الاشتقاق ثابت، بينما تعريفات الأوزان قابلة للتوسعة في سجل خارجي، ويمكن للآلة تسجيل أوزان متعلمة في الذاكرة أثناء الجلسة.

## المتطلبات

- Rust stable
- Cargo

## التشغيل المحلي

من جذر المستودع:

```bash
cargo check --all-targets
cargo test --all-targets
cargo run
```

أو استخدم سكربت التحقق:

```bash
bash scripts/verify.sh
```

عند التشغيل، يطلب البرنامج جذراً ثلاثياً وكلمة معروفة. عند عدم توفر إدخال قياسي (مثل تشغيل CI)، يستخدم المثال الافتراضي:

- الجذر: `علم`
- الكلمة: `معلوم`

المتعلم يستنتج القالب `م{1}{2}و{3}`، ويسجله في الذاكرة، ثم يجربه على الجذر `كتب` لإنتاج `مكتوب`.

## مكونات المترجم

- `src/compiler/lexer.rs`: تقسيم النص إلى رموز.
- `src/compiler/parser.rs`: بناء شجرة AST.
- `src/compiler/semantic.rs`: التحقق الدلالي.
- `src/compiler/ir.rs`: تعليمات التمثيل الوسيط الجذري.
- `src/compiler/codegen.rs`: توليد IR.
- `src/compiler/learner.rs`: استنتاج قوالب صرفية من أمثلة.
- `src/compiler/morphology.rs`: محرك الاشتقاق.
- `src/compiler/value.rs`: أنواع قيم وقت التشغيل.
- `src/compiler/memory.rs`: المتغيرات والنطاقات.
- `src/compiler/vm.rs`: الآلة الافتراضية.
- `patterns/arabic.patterns`: بيانات الأوزان الثابتة.

الأوزان المتعلمة عبر تعليمة `Ta3leemPattern` تبقى داخل سجل الآلة الحالية، ولا تُكتب إلى ملف المشروع تلقائياً.
