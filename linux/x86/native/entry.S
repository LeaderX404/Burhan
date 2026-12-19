.section .text.entry,"ax",@progbits
.global _start
_start:
    movl %esp, %eax
    pushl %eax
    call linux_entry
    ud2
.org 16, 0x90
.global linux_svc_entry
linux_svc_entry:
    jmp linux_svc
.section .note.GNU-stack,"",@progbits
