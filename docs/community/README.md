# مختبر Burhan | Community evidence gallery

[واجهة المختبر](index.md) · [إيصال البناء](evidence.json) · [البصمات](SHA256SUMS) · [بطاقة المشاركة](../media/social-preview.png)

معاينة لثلاثة نواتج تشغيل محلية حقيقية. الرابط بعد نشر GitHub Pages: https://leaderx404.github.io/Burhan/community/ — اختر رابط الحالة وشارك عنوانه `#case-1` إلى `#case-3`. لا يشغّل الموقع كودًا أو تدريبًا جديدًا، ولا يرسل بيانات إلى خادم.

## إعادة الإنتاج على Linux x86-64

أُعيد بناء كل مثال وتشغيله مرتين على بذرة برهان من [الالتزام المثبت](https://github.com/LeaderX404/Burhan/tree/cdadecf1bc124ecdddf6f28470899af624535706/لينكس/إكس86_64) وبصمة SHA-256 التالية:
`16d627c60867ff7ec81e03c5dedc99fb6000cf25a22d0ee1bfc8cb3b3978dcae`.
هذا إثبات لهذا الإصدار المثبت وليس تأهيلًا للمترجم الحالي أو لكل المنصات. التزام مصدر المشروع: `eaaae2811091c5145b3f0821bd7ccca7253060f1`.

من جذر المستودع بعد تثبيت الالتزام المحدد، ضع ملفات الأمثلة من هذا المختبر في مجلد مؤقت.
احتفظ بمجلد `examples` من المعاينة منفصلًا للتحقق. من مجلد العمل الجديد بعد تجهيز الملفات المذكورة:

```sh
seed=/absolute/path/to/بذرة1
examples=/absolute/path/to/gallery/examples
printf '%s  %s\n' 16d627c60867ff7ec81e03c5dedc99fb6000cf25a22d0ee1bfc8cb3b3978dcae "$seed" | sha256sum -c -
chmod +x "$seed"
for id in 01 02 03; do
  cp "$examples/$id.برهان" .
  "$seed" "$id.برهان" -o "$id.exe" || exit 1
  "./$id.exe" > "$id.actual.txt" || exit 1
  cmp "$examples/$id.stdout.txt" "$id.actual.txt" || exit 1
  sha256sum "$id.exe"
done
```

تطابقت ملفات التنفيذ والنواتج محليًا بين البناءين؛ بصمات ELF الموثقة مرجع لهذه البيئة لا ضمان لكل بيئة.

## المشاركة

اختياريًا، استخدم الشارة في مشروع يعتمد المكتبة أو اللغة فعلًا بعد نشر Pages:

```markdown
[![Built with Burhan](https://leaderx404.github.io/Burhan/media/built-with.svg)](https://github.com/LeaderX404/Burhan)
```

بطاقة PNG 1280×640 قابلة للرفع في إعداد Social preview. اختبر رابط Pages قبل الإعلان أو تقديم طلب إلى Awesome Lists. لا يُعلن هنا عن نشر Pages أو رفع البطاقة إلى إعدادات GitHub.

[مولد إعلان الإصدار الأصلي ببرهان](إعلان.برهان) ينشئ مسودة ثنائية اللغة من حدث إصدار منشور فقط. سير العمل اختياري بواسطة `BURHAN_ANNOUNCEMENT_DRAFTS=enabled`؛ لا يرسل إعلانًا إلى مواقع خارجية ولا يستهلك خدمة مدفوعة. راجع المسودة قبل نشرها.
