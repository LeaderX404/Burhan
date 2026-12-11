/* النواة الأولى للإقلاع — برهان
 * المعمارية: x86، نمط 16-bit الحقيقي
 * المجمع: GNU Assembler (GAS)
 */
.intel_syntax noprefix
.code16
.section .text
.global ابدأ

ابدأ:
    /* تهيئة مقطع البيانات ومسح علم الاتجاه */
    xor ax, ax
    mov ds, ax
    cld

    /* تحميل عنوان الرسالة في SI */
    mov si, OFFSET FLAT:رسالة

اطبع_رسالة:
    lodsb                       /* تحميل الحرف التالي إلى AL */
    test al, al                 /* اختبار نهاية النص */
    jz توقف

    /* استدعاء BIOS لطباعة حرف واحد */
    mov ah, 0x0E
    mov bh, 0x00
    mov bl, 0x07
    int 0x10
    jmp اطبع_رسالة

توقف:
    jmp توقف                    /* حلقة لا نهائية، مكافئة لـ jmp $ في NASM */

رسالة:
    .asciz "BURHAN"

    /* ملء القطاع حتى 510 بايت ثم إضافة توقيع الإقلاع 0xAA55 */
    .org 510, 0
    .word 0xAA55
