# P19 — Retired-language and real CLI regression parity

- The former `tests/native_retirement.test.mjs` passed all 13 tests, no skips
  or failures, before deletion. Its replacement is
  `./tools/burhan verify-retirement NEW_DIR`, also called by `verify`.
- Preserved the seven standard-library/disk fixtures (four pure libraries
  plus three disk transitions), including exact BFS header and output
  comparisons. The replacement uses the actual standalone seed.
- Preserved the recursive Rust/Cargo/toolchain filename and workflow checks.
  Native getdents64 traversal does not follow directory symlinks, and the
  workflow check recognizes the original cargo whitespace and word-boundary
  conditions (including Unicode whitespace). Negative probes rejected a
  temporary Rust file and Cargo commands with tab and NBSP separators.
- Extracted the real documentation example, tested normal and invalid input,
  validated the CLI proof trace, and ran all 14 interactive NA7W inputs in
  separate guest processes with the original ordering, count and refusal
  assertions. Tested seven exact natural-language lowerings, ran the
  generated programs, tested the alternate conditional branch, and rejected
  all four incomplete/ambiguous forms. The expected code and expected
  outputs come from the historical test, not from captured implementation
  results. The native suite passed.
- P18's 18 independent logic golden traces also passed on the actual native
  Burhan WebAssembly interpreter, with byte-identical output to the x64
  fixture. Linux/i386 and both RV32 execution and the browser adapter remain
  unqualified; retain those independent references.
- A kernel boot and the complete native-Wasm generation chain remain
  separate gates. License and visibility remain unchanged.

The remaining workflow reference was removed because the complete native
gate already calls `verify-retirement`; no GitHub Actions run was used
as evidence.
