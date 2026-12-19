/* Minimal independent host for the pinned Stage-1 x86 compiler.
 * GNU as --32; entered by Multiboot 1, with flat segments and paging off.
 * Inputs are included by basename in a private build directory.
 */
.set source_base, 0x40000
.set output_base, 0x70000
.set output_limit, 0xa0000
.set result_base, 0x1af000
.set output_port, 0xe9
.set exit_port, 0xf4

.section .multiboot,"a",@progbits
.balign 4
.long 0x1badb002, 0, -0x1badb002

.section .text,"ax",@progbits
.code32
.global _start
_start:
    cli
    cld
    mov $stack_end, %esp
    cmp $0x2badb002, %eax
    jne broken
    /* Retain the loader's cached flat segments; install our own GDT for gates. */
    lgdt gdtr
    ljmp $0x08, $flat
flat:
    mov $0x10, %ax
    mov %ax, %ds
    mov %ax, %es
    mov %ax, %ss
    mov $finish, %eax
    mov $idt + 0x20 * 8, %edi
    call gate
    mov $ignore_print, %eax
    mov $idt + 0x30 * 8, %edi
    call gate
    lidt idtr
    mov $result_base, %edi
    xor %eax, %eax
    mov $5, %ecx
    rep stosl
    mov $source, %esi
    mov $source_base, %edi
    mov $(source_end - source), %ecx
    rep movsb
    movb $0, (%edi)
    jmp seed

gate:
    mov %ax, (%edi)
    movw $0x08, 2(%edi)
    movw $0x8e00, 4(%edi)
    shr $16, %eax
    mov %ax, 6(%edi)
    ret

ignore_print:
    /* Keep compiler diagnostics out of the binary result transport. */
    iret

finish:
    cld
    mov $result_base, %esi
    cmpl $0x31485242, (%esi)
    jne broken
    mov 8(%esi), %ebx
    cmpl $1, 4(%esi)
    jne rejected
    cmp $2, %ebx
    jb broken
    /* Stage 1 can use overlapping dword stores; retain its trailing headroom. */
    cmp $(output_limit - output_base - 4), %ebx
    ja broken
    lea -2(%ebx), %eax
    lea output_base(%eax), %ecx
    cmpw $0x20cd, (%ecx)
    jne broken
    mov $20, %ecx
    mov $output_port, %dx
    rep outsb
    mov $output_base, %esi
    mov %ebx, %ecx
    rep outsb
    mov $0x10, %al
    jmp exit
rejected:
    test %ebx, %ebx
    jnz broken
    mov $20, %ecx
    mov $output_port, %dx
    rep outsb
    mov $0x11, %al
    jmp exit
broken:
    mov $0x12, %al
exit:
    outb %al, $exit_port
    cli
1:  hlt
    jmp 1b

.balign 8
gdt:
    .quad 0, 0x00cf9a000000ffff, 0x00cf92000000ffff
gdt_end:
gdtr:
    .word gdt_end - gdt - 1
    .long gdt
idtr:
    .word 256 * 8 - 1
    .long idt

/* Seed instruction bytes are position independent, as with the BIOS host. */
.balign 16
seed:
    .incbin "seed.bin"
.section .rodata,"a",@progbits
source:
    .incbin "source.burhan"
source_end:

.section .bss,"aw",@nobits
.balign 16
idt:
    .skip 256 * 8
    .skip 32768
stack_end:
.section .note.GNU-stack,"",@progbits
