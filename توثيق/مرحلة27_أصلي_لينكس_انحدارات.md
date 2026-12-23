# P27: native Linux/i386 and source-reader regression transport

No compiler frontend, raw assembler, ELF writer, runtime, or pinned target seed
was replaced. The test driver now invokes those real Burhan programs directly.

* `verify-source-read DIR`: actual regular-file descriptors, deliberately
  fragmented reads, truncation/growth after measuring the size, empty and stable
  content. The native driver uses the same checked size/read path when joining
  its host sources. The retired JS source-linker API was not a production
  dependency. This detects length changes, not same-length concurrent writes.
* `verify-i386-raw-host DIR`: exact pre-retirement independent ELF32 hash,
  CRLF, nine source diagnostics, ten invalid ELF images and exclusive creation.
* `verify-i386-seed-host DIR`: byte-identical cross-produced pinned seed and
  frozen linked source, three rejected frontend contracts, source-driven CLI
  suffix and ELF stack alignment, exact regenerated runtime and unchanged BRL1.
* `verify-i386-raw-target QEMU SEED DIR`: the actual target seed builds the
  raw assembler and writer, plus kernel statuses, byte copies, EINTR retries
  and exact QEMU syscall trace.
* `verify-linux-apps TARGET RUNNER SEED DIR` and
  `verify-i386-seed-target QEMU GENERATION DIR`: actual target CLI, UTF-8
  files, output modes and preservation, qiyas and muadalat, standalone seed
  syscall trace and the runtime edit's observable behavior. Target generation
  proof remains a separate mandatory gate.

Host tests are not hardware evidence. QEMU and GitHub Actions runner qualification
are deferred to the project's own execution platform; the CI target commands
are intentionally strict when a runner becomes available. No skipped or mock
target is counted as a successful execution. BIOS, RISC-V and legacy Wasm
references not yet migrated are retained until their replacements are covered.
