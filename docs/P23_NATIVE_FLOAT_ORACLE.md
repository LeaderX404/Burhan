# P23 — Independent binary64 oracle without JavaScript

The strict RV32I benchmark now generates exactly the former independent
IEEE-754 corpus using Burhan word primitives. There are 6,289 operand
pairs, five operations each: 31,445 total. Includes signed zero,
subnormals, infinities, NaNs, xorshift samples and concentrated samples
near cancellation. The old independent V8 oracle was run before removal.

* Input: 628,900 bytes, SHA-256 d74c077216db7775a38668ffda14211cb5b7ba56f9f3e7e1dd8c626367eef72f.
* Normalized expected output: 251,560 bytes, SHA-256 923e208bdf17188896ae284e817597ddc65d5fc02606766d314235dd2dfdebee.
* NaNs are normalized independently to match former Object.is semantics;
  all other bits remain exact, including signed zero. The generated input
  also matches the old V8 quieting of signaling NaN on Number transport.

Locally, the entire input was compared byte-for-byte with the former oracle,
and the native normalizer accepted the complete former oracle output.
The raw-code ELF wrapper, generated with the native cross core, was compared
byte-for-byte with an independent construction following the old JS fixture
specification. The first 85 operations were also executed in the native
Burhan RV32I emulator and matched all 680 normalized expected bytes.
These checks are not a proof of the generated target's
31,445 arithmetic results.

Actual strict target qualification, without Node and without a skip:

```sh
env -i PATH=/not-present ./tools/burhan verify-rv32-float /path/to/g3 /usr/bin/qemu-riscv32 ./proof-float
```

The gate invokes the generation's actual RV32I core to build the existing
soft_float and float_probe sources, packages an ELF, runs it with the
explicit strict runner, verifies exact output size, normalizes only NaNs
and compares the independent digest. The target run is deferred pending
the dedicated platform; never report the local fixture proof as a target
execution proof. The supported host compiler is unchanged. The remaining
JavaScript inventory is 25 reference files.
