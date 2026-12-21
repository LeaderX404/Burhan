# P21 — Native JavaScript retirement, first integration

Base: main 0f884fb25db301cb4eeea89d6ec722f4903bd8d7 (P20).
No Java source was found. The 35 JavaScript files were test and reference
harnesses, including the former browser adapter. P21 reduces the inventory
to 29; it does **not** claim complete JavaScript retirement.

## Qualified replacements

Run on Linux/x86-64 with a fresh output directory and empty environment:

| Former JS component | Native gate / evidence |
|---|---|
| snapshot_native.test.mjs | verify-snapshot: independent fixed AES-GCM fixture, exact restoration, nonce variation, exclusivity and tamper/wrong key/id/pin rejection |
| riscv_emulator.test.mjs | verify-rv32-emulator: 11 independently formed instruction/ELF fixtures plus real PoC emission and emulation; exact outputs/diagnostics |
| logic_sovereign.test.mjs | verify-logic-target: 18 exact traces, passed on native x64 and the native Wasm interpreter; QEMU targets required by CI, not asserted here |
| wasm_sovereign.test.mjs | verify-wasm: pinned seed, reproducible runner, actual Wasm emission/import/execution and malformed/exclusive-output rejection; qiyas runs via native cross emission |
| wasm/sovereign/browser.mjs | Retired adapter, not a claimed browser replacement. Burhan-IDE is a separate project. Native runner is the supported CLI path. |
| reference/benchmarks/p0/run.mjs | benchmark-p0: verified 3 workloads, three repetitions + warmup for current and baseline compiler; exact output, hashes, sizes and median timings. SultanC path not locally qualified. |

The snapshot fixture uses public, nonproduction key material and an
independent fixed oracle. This is not a live independent decryption of
every new randomly generated seal; the native roundtrip and AEAD vectors
are distinct evidence. Benchmark output is line-oriented, keeps artifacts
and includes process supervision overhead; see benchmarks/p0/README.md.

The original TLS implementation is unchanged. verify-tls additionally runs
the independently generated SHA boundary, HMAC, HKDF, GCM (including
16385 bytes), X25519, KeyUpdate and RSA-PSS/date vectors. Native local
loopback and wrong-PSK rejection passed. Retain the live Node/OpenSSL
oracle until its certificate, tamper-proxy and rekey peer checks are
replaced and qualified.

## Remaining mandatory work (29 files)

* 3 BIOS files: bios-a20, bios_apps, bios_sovereign; native image tests are
  not actual BIOS boot and device qualification.
* 5 Linux harnesses: linux-runner, linux_apps, linux_package, linux_seed,
  linux_x86; migrate assertions on byte layout, kernel and disk behavior.
* 3 reference/Linux x86 scripts: build, compile, seed; replace via native
  cross and actual target generations, preserve independent reference pins.
* 4 reference/RISC-V scripts: build, link, run, verify; native emulator
  gate now exercises actual PoC, but acceleration and old interfaces
  still need migration.
* 1 reference/tools/source-linker and its source_linker test: native
  import/link gates exist; retire both with the dependent Linux scripts.
* 2 reference/Wasm scripts: legacy svc host and sovereign independent
  engine wrapper; do not equate native interpreter execution with
  completed Wasm generations. Replace or formally retire the legacy ABI.
* 1 reference/x86/run and x86_emulator/x86_guest tests (3 total): port
  independent instruction, service and device contracts.
* 5 RV tests: riscv_accel, riscv_apps, riscv_backend, riscv_sovereign,
  rv32i_float. Preserve numerical and application assertions, including
  strict RV32I and the independent float oracle.
* tls_native and wasm_backend (2): remaining live TLS interoperability
  and legacy Wasm coverage.

Hosted Actions and actual i386/RV32/ARM64/BIOS qualification remain
explicitly separate and deferred to the dedicated platform. Do not
remove the remaining Node setup or change the gates to allow skips
merely to attain a file-count target. See RELEASE_HARDWARE_QUALIFICATION.md.
