# Repeatable benchmark, not a leaderboard

Native Linux x86-64, no fake competitor results. Run:

```sh
env -i PATH=/not-present ./tools/burhan benchmark-p0 ./bench-current 7
env -i PATH=/not-present ./tools/burhan benchmark-p0 ./bench-sultan 7 - /absolute/path/to/sultanc
env -i PATH=/not-present ./tools/burhan benchmark-p0 ./bench-baseline 7 /absolute/path/to/older/seed
```

Every measured executable must produce the exact independent expected UTF-8 output. The example uses seven repetitions (explicit 3–100) after one warm-up; timings include the process launch and use the median, with samples retained. Both SultanC -O0 and -O2 are recorded, not conflated. Source hashes, compiler hashes, output hashes, sizes and platform, architecture and kernel are recorded. Run on an idle dedicated machine, same hardware and compiler versions; byte reproducibility is tested across output paths, not assumed. The SultanC source fixtures are written for its documented syntax; this session lacked its binary, so they remain unqualified until the command succeeds. This corpus is deliberately small and does not establish general performance or memory safety.

The native report is line-oriented rather than JSON, and retains executables and outputs in the specified new directory. Timings include bounded process supervision (approximately 10 ms polling granularity); do not compare these directly to the retired Node timing series. Record CPU details separately for comparisons. SultanC execution remains unqualified until its binary is provided.
