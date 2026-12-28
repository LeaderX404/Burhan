# بيئة التطوير | Development container

- افتح المستودع في [github.dev](https://github.dev/LeaderX404/Burhan) للتصفح والتحرير فقط (لا طرفية أو تنفيذ هناك).
- للتنفيذ اختر Code → Codespaces → Create codespace، أو افتح المستودع محليًا في Dev Containers على Linux x86-64.
- تختبر التهيئة بصمة SHA-256 للمترجم الموجود في المراجعة، ثم تبني برنامجًا صغيرًا وتشغله قبل إتاحة الأمر `burhan`.
- لا تُنزّل مترجمًا من طرف ثالث ولا تطلب مفاتيح أو صلاحيات إضافية. صورة الحاوية الأساسية خارجية؛ تتطلب اتصالًا عند إنشاء البيئة.
- لا يُنشأ Codespace تلقائيًا. راجع [الحصص والتكلفة](https://docs.github.com/en/billing/concepts/product-billing/github-codespaces) قبل إنشاء بيئة، وأوقفها عند الانتهاء. الإعداد مخصص لـ Linux x86-64، لا يُثبت تأهيل Windows أو ARM.

```sh
printf 'اطبع_سطر 42\n' > hello.برهان
burhan hello.برهان -o hello
./hello
```
