# RV32I independent machine-code regression corpus

The numbered inputs were constructed from the independent ELF/word fixtures
in the former اختبارات/riscv_emulator.test.mjs, not from the emulator's output.
Each is the emulator's two-line hexadecimal transport (ELF and guest stdin).
The .out files are expected status, stdout hex and stderr hex.
Rejected cases have the original expected diagnostic in the native driver.
The hello fixture was obtained from the original independent PoC host, and
the gate regenerates it with the real Burhan encoder and compiler before
executing it. This tests the RV32I emulator, not actual target hardware.
