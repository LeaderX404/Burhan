# P22 — Native package contracts and RV32I encoder proof

Continues P21 on its merged tree (ba05664939a131a913ade95947d92af6800f20c8).
The supported host path remains Burhan-only; the inventory falls from 29
to 26 JavaScript reference files, not yet zero.

* verify-packages now covers the full former Linux package test:
  independently pinned byte fixtures, 26 malformed packages, source
  deletion before execution, recursion/collections/Unicode, bundled
  qiyas and assembler, nested Stage-1, invalid writer/overwrite,
  independent exact BFS1 sector bytes including reserved data, geometry,
  collision, symlink, corrupt record and four overflowing-length claims,
  transactional disk initialization and rollback, and independent IR repack.
  The native gate intentionally tests the repository-pinned seed rather
  than an environment-selected arbitrary package seed.
* verify-rv32-emulator extends the previously qualified emulator corpus
  with all 20 independently specified encoder words, rejected JAL/ADDI
  immediates, the alternate Unicode PoC with a digest recorded using the
  previous independent host, repeated exact output and rejected sources.
  verify-rv32-poc RUNNER NEW_DIR explicitly requires QEMU -cpu rv32i:
  it executes both PoC ELFs and tests the replacement rebuild-target
  negative fixed-point contract, using the current compiler's file ABI
  instead of the retired stdin-only reference ABI. Actual QEMU is deferred;
  the native emulator and independent ELF fixtures passed locally.
  RV32 seed shape is checked before invoking any runner.
* verify-wasm now compiles qiyas with the actual Wasm seed under the
  bounded build-fuel profile, compares the module byte-for-byte to the
  native cross emitter, then executes it on the native interpreter.
  A separate complete Wasm generation proof remains mandatory.

The independent live TLS/legacy Wasm oracles, x86/Linux/BIOS and other
RV32 target tests are deliberately retained until translated and verified.
See the P21 inventory minus the three retired package/backend/verify
files. Hosted Actions still fail before creating a runner job; do not
mark real hardware or external engine qualification complete.
