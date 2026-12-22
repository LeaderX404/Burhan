# Nasij: qualification and federation
## Contracts and registration

A project may publish a data-only `nasij.component.json` at its root, following
`declaration.schema.json`. It normally contains no checkout path, token,
execution command, own revision, or repository visibility. Those are not
self-reported: the trusted acquisition operator provides
`nasij.observations.v1` with id, full repo, observed commit, actual visibility,
and path + digest of the evidence file. A declaration can be reviewed
independently of the checkout. A revision in a dependency edge is a historical
upstream pin, not a claim that the current provider is identical.

Stage exact commit checkouts in a trusted root (one direct child per repo).
The shipped native x86-64 runner scans only direct directories and regular
`nasij.component.json` files; it does not execute them or recurse. A materialized
catalog component from v1 may instead be scanned via `discover`.

```text
./ecosystem/nasij/nasij-run scan /absolute/checkout-root > /tmp/manifests.txt
./linux/x86_64/seed1 ecosystem/nasij/qualify.burhan -o /tmp/nasij-qualify
/tmp/nasij-qualify discover-observed /absolute/old.json /tmp/manifests.txt /absolute/observations.json
```

The old catalog may be empty (`{"schema":"nasij.catalog.v1","components":[]}`).
Observations and declarations must correspond uniquely and exactly. The
result is topologically ordered and validated as a whole; it rejects identity
transfer, missing observations, duplicates, unknown requirements and cycles.
For GitHub, the trusted acquisition operator must resolve HEAD and verify
Git object identity and evidence bytes at the exact revision. Local scanning
is automatic; network discovery and cloning are intentionally separate from
this offline tool. Store internal observations and catalogs in access-controlled
storage; do not commit private metadata to a future public history.

## Executing an operator-reviewed recipe

The separate recipe is **not** supplied by a repository declaration. The operator
chooses which reviewed code and artifacts may run, absolute executable/working
directory paths and exact argv, expected stdout/stderr SHA-256, pinned input
files (including stdin if used), and declared capabilities covered by each
integration case. No shell expansion, command strings, inherited environment,
or credentials are used by the runner. This is not a sandbox: reviewed code
can access what the local user can access. Run in a dedicated disposable
account/VM without secrets; allow only required loopback or external observers.
The host primitive times out the direct child; it is not a process-tree
sandbox. Paths and digests are trusted local inputs. Symlink/concurrent
mutation attacks are out of scope for a trusted private checkout. A receipt
is local evidence, not a remote signed attestation.

The structural format is `qualification.schema.json`. For a test that reads stdin,
specify an absolute file and include it as a pinned input; empty stdin means
/dev/null. Every input, executable and both output streams are hashed with
Burhan SHA-256. Inputs and executable are checked before and after execution.
A new output directory and exclusively created files prevent overwrites.
The execution plan binds the exact catalog bytes, revision, test type, coverage,
argv and input/output digests. Each receipt binds the entire plan and has a
row for every case in order. Nonzero exit, output mismatch, missing files,
invalid/partial receipts and changed logs do not qualify the test.

```text
/tmp/nasij-qualify prepare /absolute/catalog.json /absolute/recipe.json > /absolute/plan.tsv
./ecosystem/nasij/nasij-run --execute-trusted /absolute/plan.tsv /absolute/new-receipts
/tmp/nasij-qualify gate /absolute/catalog.json /absolute/recipe.json /absolute/new-receipts
/tmp/nasij-qualify gate-batch /absolute/catalog.json /absolute/batch-index.json
```

The batch index has schema `nasij.batches.v1` and `batches` containing
`{"recipe":"/absolute/recipe.json","receipt":"/absolute/receipts"}` entries.
It supports up to 64 batches and 256 distinct cases. Each case belongs to the
catalog's observed revision. Reuse of a case ID across batches is rejected.
A recipe can have up to 128 cases, 48 nonempty argv entries, 32 inputs and 32
covered capabilities per case, subject to the existing JSON parser and
64 KiB UTF-8 plan/log limits. Large suites should use independent component
batches. The raw runner hashes binary inputs in a streaming fashion up to
the existing 512 MiB hash limit; the gate's independent log check supports
UTF-8 logs up to 64 KiB.

`gate` returns 0 for qualification-ready; 2 for a structurally valid report
with unmet conditions; 1 for an invalid or incomplete evidence set. The
aggregate distinguishes build, smoke, integration, partial capability
coverage and roadmap-only components. It requires at least one deployable
component, no failures, successful integration coverage for every declared
capability of deployable components, and exact provider pins. A roadmap-only
component is never certified. Unpinned or drifted edges are actionable
blockers; a successful test against a newer provider is NOT silently rewritten
as an upstream pin. The output always has publication_authorized=false:
only the operator can decide to publish. The model proves the named tests,
not absence of defects, production qualification, OS independence or all
targets. Public views remain separate from private evidence.

## Independent native witnesses

`nasij-run sha256 /absolute/file` prints SHA-256 of a file.
`--pair-trusted SERVER CLIENT PORT` is a bounded two-process local test
harness, passing the same unprivileged port to both explicit programs.
`--observe-trusted SECONDS EXPECTED_SHA NEW_LOG EXE [ARGS...]` checks the
exact observed stdout of a deliberately halting guest at the bounded
deadline. It explicitly requires elapsed timeout, exit 124 and exact digest,
not just a boot process that failed to crash. These are trusted-only
subcommands; use them as pinned executables in a verified recipe, not as
manifest instructions. QEMU and a guest's firmware are independent witnesses
for the relevant target; not dependencies of Nasij or requirements for tests
that do not select them.

## Rebuild the native runner

The checked-in executable is a Linux x86-64 ELF generated from Burhan source,
the existing host primitives, hash implementation and word-core/ELF
backend. Its SHA-256 is in `nasij-run.sha256`. To rebuild, choose a new absolute
output directory. From the Burhan root (ROOT denotes the absolute path):

```text
./linux/x86_64/seed1 ecosystem/nasij/build-runner.burhan -o OUT/compose
OUT/compose ROOT ROOT/ecosystem/nasij/runner.raw.burhan > OUT/runner.burhan
./linux/x86_64/seed1 linux/x86_64/link_core.burhan -o OUT/gen-core
OUT/gen-core ROOT > OUT/word-core.burhan
./linux/x86_64/seed1 OUT/word-core.burhan -o OUT/word-core
./linux/x86_64/seed1 x86/link.burhan -o OUT/gen-elf
OUT/gen-elf ROOT > OUT/link-elf.burhan
./linux/x86_64/seed1 OUT/link-elf.burhan -o OUT/link-elf
OUT/word-core < OUT/runner.burhan > OUT/runner.hex
OUT/link-elf OUT/runner.hex OUT/nasij-run
OUT/nasij-run sha256 OUT/nasij-run
```

The redirections express stdin/stdout transfer, not a required shell script.
The runner is built and executed with no PATH-installed compiler, Python,
JavaScript, Rust, C or shell subprocess. Linux supplies process, directory
and file syscalls. The acquisition operator and external target observers
are outside the native execution engine.

## Tests

```text
./linux/x86_64/seed1 ecosystem/nasij/tests.burhan -o OUT/catalog-tests
./linux/x86_64/seed1 ecosystem/nasij/qualification-tests.burhan -o OUT/qualification-tests
OUT/catalog-tests
OUT/qualification-tests
```

For an end-to-end fictional fixture, compile
`fixtures/qualification-probe.burhan` and `example-recipe.burhan` with seed1;
pass the absolute probe binary, its runner-computed SHA-256, absolute probe
source, source SHA-256 and absolute working directory as the five arguments
to the example recipe generator. Use the existing `fixtures/catalog.json`
with prepare/execute/gate. The probe succeeds while the gate deliberately
returns 2: the fictional catalog's other components and dependency pins are
not qualified by one successful test. This prevents the common false
positive of declaring an entire ecosystem ready after one probe.

Private release evidence is maintained outside Git history; fixture files
contain no real internal repo revisions. The real cross-project verification
used exact checkout snapshots and 11 component batches with 31 successful
cases; report scope and remaining blockers are preserved in the internal
release bundle rather than claiming every component production-ready.
