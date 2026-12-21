# P26 — retire A20 and i386 linker JavaScript helpers

Native A20 fixture creator preserves the exact historical patterns, patch
offsets, and untouched bytes. Independent retired fixture generator and
native tool produced all four identical 1 MiB images (two loaders; two
patch profiles); full native gate pins the four SHA-256 digests. Actual
BIOS boot is separate and mandatory: fallback exit 33 with exact payload,
forced failure exit 41 with empty serial. The remaining BIOS test suites
call the native gate with the QEMU absolute path (16 MiB or 128 MiB
profiles). Actual QEMU is unavailable here; no boot is asserted.

Native i386 cross emission regenerates the pinned ELF seed and 142368
bytes of linked compiler source, compared byte for byte against the
previous independent JavaScript linker. The frozen independent source
digest (SHA-256 fccbff738ba5fdc34c183e23ab6f1d5f20220628b08b4ad3eded9f97f152823e)
is now checked during cross qualification and by the remaining actual
i386 target test. Treat it like the pinned seed: update only with a
reviewed change to the linked source/runtime and independently verified
evidence, never automatically. Actual i386 self-hosting remains a target
qualification; a native x86-64 cross build is not target execution.

```sh
env -i PATH=/not-present ./tools/burhan verify-i386-link /tmp/i386-link-proof
env -i PATH=/not-present ./tools/burhan bios-a20-fixtures image.img /tmp/a20-fixtures
env -i PATH=/not-present ./tools/burhan verify-bios-a20 /usr/bin/qemu-system-i386 image.img expected.serial 16M /tmp/a20-boot-proof
```

No production compiler, device emulation or BIOS loader was replaced.
Nineteen JavaScript files remain; the obsolete standalone JS source linker
and its descriptor mutation tests are intentionally retained until actual
native import-read contract parity is resolved.
