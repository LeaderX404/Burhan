OUTPUT_ARCH(i386)
ENTRY(_start)
PHDRS { code PT_LOAD FLAGS(5); data PT_LOAD FLAGS(6); stack PT_GNU_STACK FLAGS(6); }
SECTIONS {
    . = 0x08049000;
    .text : { KEEP(*(.text.entry)) *(.text .text.*) *(.burhan.code) } :code
    .rodata : { *(.rodata .rodata.*) *(.burhan.meta) } :code
    ASSERT(_start == 0x08049000, "unexpected i386 entry")
    ASSERT(linux_svc_entry == 0x08049010, "unexpected i386 service trampoline")
    . = ALIGN(0x1000);
    .data : { *(.data .data.* .got .got.*) } :data
    .bss (NOLOAD) : { *(.bss .bss.* COMMON) } :data
    /DISCARD/ : { *(.eh_frame* .comment .note*) }
}
