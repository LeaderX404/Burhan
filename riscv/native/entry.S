.section .text.entry,"ax",@progbits
.option norvc
.option norelax
.globl _start
.type _start,@function
_start:
    j rv_entry
    .org 16, 0
.globl rv_service_trampoline
.type rv_service_trampoline,@function
rv_service_trampoline:
    j svc
