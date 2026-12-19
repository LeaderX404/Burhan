# أول خرج طرفي لبرهان على RV32I بلا نظام تشغيل

هذا اختبار محدود لمنصة **QEMU virt**. يقرأ مترجم برهان سطرًا مثل
`اطبع "سيادة"` ويصدر ELF32 أصليًا. يرسل البرنامج بايتات UTF-8 إلى UART
من خلال سجلات الذاكرة، ثم ينهي QEMU بنجاح. لا يوجد Linux أو OpenSBI أو
مضيف C أو `ECALL` داخل البرنامج. يُستخدم مترجم WASM الموجود وقت البناء
فقط، ولا يُنقل إلى ELF.

```sh
node riscv/virt.mjs riscv/hello.burhan hello-virt.elf
qemu-system-riscv32 -M virt,accel=tcg -cpu rv32 -m 32M -smp 1 \
  -bios none -kernel hello-virt.elf -display none -serial stdio \
  -monitor none -nic none -no-reboot
node --test tests/riscv_virt.test.mjs
```

الناتج المتوقع `سيادة` ثم سطر جديد، وحالة خروج 0 من جهاز SiFive Test
وليس من مهلة. يفحص الاختبار ترويسة ELF، والحفاظ على مثال Linux، وفي وجود
QEMU يفحص بايتات UART وحالة الخروج حرفيًا. لتحديد محاكي بعينه اضبط
`QEMU_SYSTEM_RISCV32`. إذا لم يكن QEMU متاحًا يُتخطى اختبار UART مع
ذكر السبب، ولا يُعتبر أنه نجح.

يبدأ ELF عند `0x80000000` في DRAM. يستخدم المرسل NS16550 عند
`0x10000000`؛ ينتظر إشارات الجاهزية والتفريغ ثم يكتب `0x5555` إلى
جهاز اختبار QEMU عند `0x00100000`. هذه العناوين وعلامة الخروج خاصة
بـ QEMU virt وليست جزءًا من ISA. الاختبار لا يثبت إقلاعًا على FPGA أو
سيليكونًا، ولا يشغّل مكتبة تطبيقات برهان أو المترجم فوق العتاد. يلزم لهدف
حقيقي تثبيت خريطة ذاكرة وإعادة ضبط وأداة إخراج مناسبة لتلك اللوحة.

المراجع: [دليل QEMU لمنصة virt](https://www.qemu.org/docs/master/system/riscv/virt.html)،
[خريطة المنصة في QEMU 10.0.13](https://gitlab.com/qemu-project/qemu/-/blob/v10.0.13/hw/riscv/virt.c)،
[جهاز SiFive Test في QEMU 10.0.13](https://gitlab.com/qemu-project/qemu/-/blob/v10.0.13/hw/misc/sifive_test.c).
