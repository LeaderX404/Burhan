# Repeatable benchmark, not a leaderboard

Native Linux x86-64, no fake competitor results. Run:

```sh
node tests/reference/benchmarks/p0/run.mjs
SULTANC=/absolute/path/to/sultanc node tests/reference/benchmarks/p0/run.mjs
BURHAN_BENCH_BASELINE=/absolute/path/to/older/seed node tests/reference/benchmarks/p0/run.mjs
```

Every measured executable must produce the exact independent expected UTF-8 output. The default is seven repetitions after one warm-up; timings include the process launch and use the median, with samples retained. Both SultanC -O0 and -O2 are recorded, not conflated. Source hashes, compiler hashes, output hashes, sizes and host details are recorded. Run on an idle dedicated machine, same hardware and compiler versions; output-size equality is tested across output paths, not assumed. The SultanC source fixtures are written for its documented syntax; this session lacked its binary, so they remain unqualified until the command succeeds. This corpus is deliberately small and does not establish general performance or memory safety.
