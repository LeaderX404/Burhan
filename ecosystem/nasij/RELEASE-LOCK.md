# Nasij: immutable release candidate lock

`release-lock.burhan` is a native Burhan CLI. Freeze a reviewed catalog once, then
verify the identical candidate later instead of assigning a moving `main` ref.
The lock identifies each revision and the exact registry proof digest; it records
both historical dependency pins and the selected candidate revision separately.
It never asserts that the latter is compatible with the former.

From the Burhan repository root, choose non-existing output paths:

```text
./linux/x86_64/seed1 ecosystem/nasij/release-lock.burhan -o /tmp/nasij-release-lock
./linux/x86_64/seed1 ecosystem/nasij/release-lock-tests.burhan -o /tmp/nasij-release-lock-tests
/tmp/nasij-release-lock-tests
/tmp/nasij-release-lock freeze /absolute/catalog.json > /absolute/candidate.json
/tmp/nasij-release-lock verify /absolute/catalog.json /absolute/candidate.json
```

`candidate_sha256` hashes the canonical JSON of the component and dependency
records in deterministic topological order. The registry's declaration array
order is preserved within each component. A change to visibility alone does not
change source identity; revision, capabilities, proof, or dependency changes
invalidate the lock. Verification regenerates the complete record and compares
canonical JSON, including flags and candidate digest; a lock cannot be used to
waive the separate qualification gate.

The lock contains repo identities even when their repositories are private.
**Keep it private** until the owner has cleared every included identity and
revision for disclosure. Do not commit live private catalogs, locks, logs or
paths to a history intended for public release. The `public` catalog operation
remains the separate visibility-filtered projection. The lock is neither a
signature, source archive, secret scanner, acquisition tool, permission grant,
nor a production-readiness certificate. It does not modify any Git refs or
visibility. Exact source-byte and log verification remains the operator's job,
and `qualify gate-batch` must still pass before claiming full qualification.
