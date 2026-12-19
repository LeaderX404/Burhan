OUTPUT_FORMAT(elf32-i386)
ENTRY(_start)
PHDRS {
  code PT_LOAD FLAGS(5);
  memory PT_LOAD FLAGS(6);
}
SECTIONS {
  . = 0x00400000;
  .text : { KEEP(*(.multiboot)) *(.text) *(.rodata) } :code
  . = ALIGN(4096);
  .bss (NOLOAD) : { *(.bss) } :memory
  /DISCARD/ : { *(.note.GNU-stack) }
}
