# Release hardware qualification (separate from licensing)

Use a trusted Linux/x86-64 host with QEMU system and user-mode emulation.
The bzImage must support IA32 emulation, uncompressed initramfs,
devtmpfs, procfs and a serial console. Use explicit paths to local QEMU
binaries. Every output directory must be new. No GitHub Actions is needed.

## Actual Linux kernel boot

```sh
env -i PATH=/not-present ./tools/burhan verify-linux-guest /path/to/bzImage /usr/bin/qemu-system-x86_64 ./proof-linux-guest
```

This runs the actual ELF32 loader in an isolated VM without a guest NIC
or disk, rebuilds its compiler and checks all three seed files. Retain
the serial and error logs; a zero QEMU exit without the exact success
line is a failure. Image generation alone is not a boot.

## Actual target execution and logic

```sh
env -i PATH=/not-present ./tools/burhan verify-target i386 /usr/bin/qemu-i386 ./proof-i386
env -i PATH=/not-present ./tools/burhan verify-target rv32i /usr/bin/qemu-riscv32 ./proof-rv32i
env -i PATH=/not-present ./tools/burhan verify-target rv32 /usr/bin/qemu-riscv32 ./proof-rv32
env -i PATH=/not-present ./tools/burhan verify-logic-target i386 /usr/bin/qemu-i386 ./proof-logic-i386
env -i PATH=/not-present ./tools/burhan verify-logic-target rv32i /usr/bin/qemu-riscv32 ./proof-logic-rv32i
env -i PATH=/not-present ./tools/burhan verify-logic-target rv32 /usr/bin/qemu-riscv32 ./proof-logic-rv32
```

Strict RV32I is explicitly selected by the native driver. The native ARM64
cross-emission evidence alone is not execution. Use a trusted
`qemu-aarch64` to qualify the ARM64 runtime separately. Keep reference
coverage until each corresponding execution path is exercised.

## Actual interpreter-only WebAssembly generations

```sh
env -i PATH=/not-present ./tools/burhan verify-wasm-generations ./proof-wasm-generations
```

This is intentionally a long-running proof. Preserve every build artifact.
It must run through both compiler generations and compare final seeds
and intermediate outputs; the independent Node reference and a native
cross emitter cannot substitute for it.

```sh
env -i PATH=/not-present ./tools/burhan verify-na7w-wasm-wire ./proof-wasm-wire
```

This is a separate application-level test of complete CLI wire parity.
It does not qualify the compiler's self-hosting chain, or the browser's
virtual file adapter.

Do not mark the launch ready, or delete an independent reference, merely
because a cross emitter or static image check succeeded.
