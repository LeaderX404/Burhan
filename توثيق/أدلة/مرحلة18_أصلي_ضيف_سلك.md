# P18 — Native guest image and CLI wire parity

Scope: retire the NA7W JavaScript wire test only after comparing the existing
independent oracle, introduce a Shell-free Linux guest harness, and migrate
portable logic trace fixtures without deleting unqualified platform references.
The release license and repository visibility are deliberately unchanged.

## Qualified

- Original NA7W wire suite: 86 passed, zero failed/skipped (85 dialogues and
  the corpus contract). Replacement: all 85 dialogues and corpus contract
  passed via separate `package` / `exec` invocations and JSON state returned
  by the preceding process, not a direct call to the application's reducer.
- The native Linux guest archives built twice with an empty environment and
  no executable PATH were byte-identical (352168 bytes, SHA-256
  `79a9edf2b097a360b9811226a31488aad43a52f474d29fa38e1f950f333db5bd`).
  An independent CPIO reader checked the 27 file/directory/device entries,
  their modes, source bytes and the trailer. The compiled init accepted the
  unpacked layout in explicit host inspection mode, and rejected starting
  normally outside PID 1. None of these checks represents a kernel boot.
- The logic golden source and expected traces encode the 18 independent
  historical expectations, rather than collecting expected values from the
  inference implementation.

## Unqualified paths retained

- Actual Linux guest execution: no QEMU system executable or compatible
  kernel in the local environment. Package retrieval was unavailable.
  Run `verify-linux-guest BZIMAGE QEMU NEW_DIR` with trusted local binaries.
  Retain the historical Shell test until actual boot parity is established.
- The independent Wasm reference completed all three identical generations
  (seed SHA-256
  `ed2a992c707d286463da31ef8a6bcbc11b49e2a33a5d9e530c0e8cb8d99a4103`).
  The actual Burhan interpreter produced matching generation-two link-core,
  core source, core module, link-runtime and runtime source. The full
  interpreter-only generation chain is **not yet qualified**.
- The old logic test includes i386, RV32I, RV32IMFD and a browser adapter
  reference. Keep that test and the remaining independent or browser
  JavaScript until the corresponding execution gates have passed. The
  native replacement does not claim browser compatibility.
