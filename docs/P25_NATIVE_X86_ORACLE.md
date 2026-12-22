# P25 — x86 emulator and Stage-1 independent native verification

The existing Burhan x86 emulator, compiler and BIOS builder are unchanged.
verify-stage1 now consumes independently constructed raw machine-code and
BRH1/BXM1 records in addition to prior native assertions. It checks four
byte-identical Stage-1 generations, relocated source and rejected missing
source/bad seed, four exact Arabic acceptance programs, raw and textual
assembler, syntax/size/NUL diagnostics, exclusive output, six forged
BRH1 cases, SIB/ModRM, byte lanes, signed arithmetic flags, calls, stack,
REP, bounded fuel, faults, unsupported instructions and virtual IRQ/ATA.
The raw BXM1 framing exercises exact status/register/console/RAM fields,
truncated request and zero fuel, pinned Stage-1 output bytes and four
exact in-memory program counters. It also checks independently rebuilt
deterministic signed BIOS run images and public CLI assembler/logic output.

The actual BIOS comparison is a separate strict, no-skip QEMU gate:

```sh
env -i PATH=/not-present ./tools/burhan verify-stage1 ./proof-stage1
env -i PATH=/not-present ./tools/burhan verify-bios-stage1 /usr/bin/qemu-system-i386 ./proof-bios-stage1
```

The first gate succeeds on native x86-64. The second must compare actual
BIOS serial-emitted machine code against the native emulator for the two
original examples. It is unqualified here because actual QEMU is deferred.
The native full host verification also checks VGA image overwrite rejection.

The obsolete JavaScript guest adapter and two x86 emulator tests retire.
The single older WASM cross-bootstrap assertion is preserved in the
remaining legacy WASM test, not reclassified as native sovereign Wasm
proof. Optional original i386-host execution is not asserted locally;
its native build/target qualification remains independent.
Twenty-one JavaScript reference files remain.
