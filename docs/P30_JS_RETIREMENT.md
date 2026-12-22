# P30 — Native JavaScript retirement closure

Scope: the Burhan repository (not the separately maintained browser IDE).
P27–P30 retire the last 19 tracked JS/MJS files: seven in P27, six in
P28, three in P29 and the final three in P30. The original reference
sources and earlier independent reference results remain in Git history.

| Group | Native acceptance path | Integration |
|---|---|---|
| Source linker / descriptor read | verify-source-read; fixed-output and error contracts | P27 / #85 |
| i386 raw and standalone seed | verify-i386-raw-host, verify-i386-raw-target, verify-i386-seed-host, verify-i386-seed-target, verify-linux-apps | P27 / #85 |
| RV32 legacy / apps | verify-rv32-legacy-host, verify-rv32-app-emulator, verify-rv32-wasm-apps, strict RV32I Linux gates | P28 / #86 |
| BIOS / Stage-1 / packages | verify-bios-fixtures, verify-bios-channel, verify-bios-native-stage1, verify-bios-native-apps | P29 / #88 |
| Historical and sovereign WebAssembly | verify-legacy-wasm, verify-wasm, verify-na7w-wasm-wire, verify-wasm-generations, rebuild-x64-wasm | P30 |

## Historical Wasm

The old module imports `burhan.svc`, not the modern `burhan.syscall`.
The private test variant is linked from the **same** existing Wasm decoder
and executor and the existing Linux/i386 word-level value runtime, with
the existing x64 system-call adapter. Only the source linkage, exact old
section/import contract, service dispatch and arena relocation are new.
The original front end, emitter, value operations and production Wasm
instruction interpreter remain in place.

The legacy decoder excludes all memory/load/store instructions. The
value runtime has a separate 256 MiB arena within the runner's mapped
region; addresses are checked at source link time and the whole private
program runs as a bounded child of the driver. Only historical value
services are exposed. Output is committed exclusively after successful
completion. This is a regression test variant, not a general untrusted
Wasm sandbox.

The existing x64 seed separately builds and executes the actual legacy
emitter. The private runner then executes Seed-1 to produce Seed-2, and
Seed-2 to produce Seed-3. All four files (including the independent native
emission) are identical: 34,575 bytes, SHA-256
`6f3b25cde6a8326ad85b511573024b62a7523b402ec8078c9711313868458209`.
The legacy module itself is unchanged. The tests execute the minimum
language program and reject malformed source, cross-scope jumps,
exhausted fuel and an injected linear-memory instruction. The full
93-case updated na7w corpus passed through actual legacy Wasm; the
driver also compares actual execution of four confirmed explicit forms.

## Qualification boundary

The native host gates from P27–P29 passed as described in the relevant
PRs. [Release evidence](RELEASE_LICENSE_EVIDENCE.md) separately records
the actual QEMU-user i386, RV32I and ARM64 generation proof. P29's native
BIOS image, package/corruption and QMP peer fixtures passed; actual
QEMU-system boot (VGA/A20/BFS, multi-generation Stage-1 and BRHAPP1) and
physical hardware are not certified by those fixtures. They remain
explicit strict gates for the dedicated platform.

P30 reproduced the native Wasm runner from source and executed the
real sovereign seed to compile qiyas, compared the resulting module
against independent native emission, and executed the module successfully.
The previously qualified independent WebAssembly engine generations
are historical evidence, not a claim of complete native-interpreter
generation qualification. The full native Wasm three-generation and
Wasm-to-x64 jobs are mandatory (separate 360-minute jobs), without
Node fallback or workflow_dispatch-only guards. They must complete
before final full sovereign Wasm release certification. No partial
output counts as a pass.

## Regression guard

```sh
git ls-files -- '*.js' '*.mjs' '*.cjs' '*.jsx' '*.ts' '*.mts' '*.cts' '*.tsx'
env -i PATH=/not-present ./tools/burhan verify /tmp/native-proof
env -i PATH=/not-present ./tools/burhan verify-legacy-wasm /tmp/legacy-wasm
env -i PATH=/not-present ./tools/burhan verify-wasm /tmp/sovereign-wasm
env -i PATH=/not-present ./tools/burhan verify-na7w-wasm-wire /tmp/wire-proof
env -i PATH=/not-present ./tools/burhan verify-wasm-generations /tmp/wasm-generations
env -i PATH=/not-present ./tools/burhan rebuild-x64-wasm wasm/sovereign/seed1.wasm /tmp/x64-from-wasm
cmp linux/x86_64/seed1 /tmp/x64-from-wasm/seed
```

The first command must print nothing. CI checks this explicitly.
GitHub's infrastructure actions are separate from project runtime and
test tooling; no Node setup or Node command is used by project gates.
