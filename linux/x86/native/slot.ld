OUTPUT_ARCH(i386)
ENTRY(_start)
PHDRS {
    code PT_LOAD FILEHDR PHDRS FLAGS(5);
    data PT_LOAD FLAGS(6);
    app PT_LOAD FLAGS(5);
    stack PT_GNU_STACK FLAGS(6);
}
SECTIONS {
    . = 0x08049000;
    .text : { KEEP(*(.text.entry)) *(.text .text.*) } :code
    .rodata : { *(.rodata .rodata.*) } :code
    runtime_end = .;
    ASSERT(_start == 0x08049000, "unexpected i386 entry")
    ASSERT(linux_svc_entry == 0x08049010, "unexpected i386 service trampoline")
    . = ALIGN(0x1000);
    .data : { *(.data .data.* .got .got.*) } :data
    ASSERT(SIZEOF(.data) == 0, "slot runtime must use zero-initialized mutable state")
    .bss (NOLOAD) : { *(.bss .bss.* COMMON) } :data
    ram_start = ADDR(.bss);
    ram_end = ADDR(.bss) + SIZEOF(.bss);
    ASSERT(. < 0x10000000, "overlap with the application slot")
    . = 0x10000000;
    .burhan.slot : { KEEP(*(.burhan.slot)) } :app
    /DISCARD/ : { *(.eh_frame* .comment .note*) }
}
