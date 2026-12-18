OUTPUT_ARCH(riscv)
ENTRY(_start)
SECTIONS {
    . = 0x11000;
    .text : { KEEP(*(.text.entry)) *(.text .text.*) }
    .rodata : { *(.rodata .rodata.* .srodata .srodata.*) }
    .data : { *(.data .data.* .sdata .sdata.* .got .got.*) }
    ASSERT(_start == 0x11000, "unexpected entry address")
    ASSERT(rv_service_trampoline == 0x11010, "unexpected service trampoline")
    ASSERT(SIZEOF(.data) == 0, "runtime cannot contain initialized mutable data")
    ASSERT(. <= 0x30000, "runtime exceeds template prefix")
    . = 0x400000;
    .bss (NOLOAD) : { *(.bss .bss.* .sbss .sbss.* COMMON) }
    . = ALIGN(16);
    __rv_heap_start = .;
    ASSERT(__rv_heap_start < 0x4400000, "runtime arena exhausted")
    /DISCARD/ : { *(.eh_frame* .comment .note* .riscv.attributes) }
}
