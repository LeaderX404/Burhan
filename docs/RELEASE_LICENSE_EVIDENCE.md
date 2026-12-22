# Release licensing and local qualification evidence

The thirteen Burhan ecosystem repositories have a scoped licensing policy.
Apache-2.0 covers the compiler, engines and systems; MIT covers the selected
small developer tools. No prior rights are revoked. The GPL historical
notice for the BIOS font is kept; the modified Unifont 15.1.01 bitmap subset
is distributed under the upstream OFL-1.1 option, with its own complete text
and attribution. The project must provide those files with BIOS releases.
No font bytes were changed. See [LICENSING.md](../LICENSING.md).

## Native stdlib packaging

The native driver snapshots and pins the Apache LICENSE before creating
an output archive. No font is included in this archive. These checks ran
with `env -i PATH=/not-present` on the P28 sources plus this packaging fix:

- Two complete native archives equal byte for byte (cmp 0), SHA256
  `781c32b4c01a2875fc26f1eb8e80637758d6d4967258214c8d90dec35fd7bc6e`.
- Independent tar reader found `burhan-stdlib-0.1.0/LICENSE` and compared
  its contents with the root LICENSE (cmp 0), SHA256
  `c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4`.
- Missing or altered license failed before destination archive creation.
- Two native driver builds match (cmp 0), SHA256
  `2aa0e96c50a0b5c40c069871d59717c7f3bd289cf2caf9d4d1fab9857edcd382`.

Historic library payload/version are unchanged. Distribute the new archive
as a distinct artifact rather than replacing published files silently.

## Actual target qualification (unchanged P26-P28 seed bytes)

Local Linux/x86-64, QEMU user version 10.0.13. For each row, the seed
executed both following compiler generations, which matched byte for byte.

| Target | SHA256 (all three) | Gate |
|---|---|---|
| x86-64 | `c60749a53cf25b9ff7a0a896bc3cf45d859c98ee6f6454cfa89d0baa9542abbd` | verify-x64, exit 0 |
| i386 | `b305c9262653f029e7bc0510fc0f05f6f9b951a0f8528201fc6d16023419cb80` | verify-target, 12 runtime cases, exit 0 |
| ARM64 | `4125b170872f22fbf234e9fb85112014fc5c78458f02f090e8246e17a2871884` | verify-target, 12 runtime cases, apps and libraries, exit 0 |
| RV32I (strict `-cpu rv32i`) | `aec8d24c2cdfa3ce59e040699032b684c7a45283dced987c64b40ceca6c19d38` | verify-target, 12 runtime cases, exit 0 |

Merged P27 native gates verify-source-read, verify-linux-apps i386,
verify-i386-raw-target and verify-i386-seed-target all passed locally on
actual descriptor/kernel ABI and QEMU user paths (no skips). Upstream
P27 and P28 retired thirteen JS files in total. No reference was deleted
by the packaging change itself. QEMU user does not establish real hardware
performance or actual guest kernel boot.

Actual guest initrd rebuilt independently with SHA256
`79a9edf2b097a360b9811226a31488aad43a52f474d29fa38e1f950f333db5bd`.
At that earlier checkpoint, actual QEMU-system boot had not been qualified.
See the newer local QEMU evidence below. Full native Wasm compiler generations
remain an independent gate; no partial run or Node-engine run substitutes
for those generations. This document is not a full Git-history publication audit.

## Linux x86-64 starter export

`release-linux-x64 NEW_DIR` exports a fixed allowlist: the unchanged,
qualified x86-64 seed, two examples, a quickstart, Apache LICENSE and
notices, and SHA256SUMS. It does not export the repository history,
experimental targets, test data, private inventory, or BIOS font. It
checks the seed and license against the qualified hashes before creating
the destination and never overwrites an existing destination.

`verify-release-linux-x64 NEW_DIR` compares two exports, compiles and runs
both examples from the standalone bundle with an empty environment,
and rejects an existing output and an incomplete unqualified source.
This is executable release preparation, not publication, full-history
audit, physical BIOS qualification, or complete native Wasm generation proof.

## Native Linux guest and BIOS Stage-1 qualification

Tested at the code revision `a994b9dcb1a670292ebb7966eaeb35a1b88e28e9` on QEMU system 10.0.13 using
Debian trixie `linux-image-6.12.117+deb13-amd64=6.12.117-1`. The kernel
SHA-256 was `14159c607ad9762133db41e479dafecde1d6a5fe715a8d65d292a3262e4b6bed`.

- `verify-linux-guest` exited 0, ran an ELF32 program compiled in the real
  Linux guest, rebuilt two i386 seed generations, and reported the exact
  `BURHAN_GUEST_PASS` marker. Seed-1, Seed-2 and Seed-3 all had SHA-256
  `b305c9262653f029e7bc0510fc0f05f6f9b951a0f8528201fc6d16023419cb80`.
  This replaces the old external Shell/BusyBox evidence path; its source
  remains in the pre-retirement commit above, not in the active tree.
- `verify-bios-native-stage1` exited 0 with three actual compiler generations,
  the sovereign program, A20 boot and fail-closed cases, and 64,000 compared VGA
  framebuffer bytes. Stage-1 binary SHA-256 was
  `51579067576d3dac2bd56b26af93d371ac822bc6a1dcd02a6c8381090e321f9f`.

- `verify-bios-native-apps` exited 0, with three compiler generations, twelve
  runtime cases, qiyas/muadalat/sales, live COM1, persistent BFS, and native
  BRHAPP1 execution rejecting 23 malformed binaries. This was a real second
  QEMU-system BIOS job, not a static fixture.

These measurements qualify only the tested virtual machines. They do not
certify physical hardware or complete native Wasm generation parity.
