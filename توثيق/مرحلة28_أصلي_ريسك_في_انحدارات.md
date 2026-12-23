# P28: native RISC-V reference retirement

The existing RISC-V compiler, encoder, emulator, service bridge and pinned
seed binaries are unchanged. The native driver executes them directly.

- `verify-rv32-legacy-host`: six SHA-256 golden vectors captured from the
  former independent JS/Wasm reference (linked compiler, two linked apps,
  and all three machine transports); repeat emission; unknown label and
  unsupported module diagnostics. The actual Burhan service bridge is linked
  into the existing native instruction emulator, with strict frame checks,
  wrong mode/truncation refusal, and exact qiyas/muadalat outputs.
- `verify-rv32-app-emulator`: cross-build the pinned RV32I seed, produce an
  actual C-free application, check ELF32 and execute it in the *unaccelerated*
  native Burhan instruction emulator.
- `verify-linux-apps` and `verify-linux-cli` use both RV32 target profiles in
  mandatory QEMU CI, including `-cpu rv32i` for the strict profile.
- `verify-rv32-wasm-apps` compares exact three application/control outputs
  between strict RV32I QEMU and the supported sovereign Wasm seed/runner.
  This replaces the former comparison to the historical `burhan.svc` Wasm
  profile; that distinct legacy profile is not claimed to have been tested
  by the sovereign comparison.

Host proofs passed with an empty PATH. Actual QEMU target qualification is
deferred, not skipped or credited as passed. No target seed changed.
