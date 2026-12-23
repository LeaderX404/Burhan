# Get started with Burhan

Burhan is an Arabic-first programming language. The first distribution target is **Linux x86‑64** (including WSL on x86‑64). The starter runs locally. It does not need Rust, Node.js, a network connection, or access to the development repository.

## Run your first program

Get the Linux x86‑64 starter archive from the release you are using, extract it, then run these commands **inside the extracted directory**. Choose output names that do not already exist.

```sh
sha256sum -c SHA256SUMS
./burhan 'مرحبا.برهان' -o hello
./hello
```

The output is `13`. The example reads:

```text
اجعل مجموع = 6 + 7
اطبع_سطر مجموع
```

The first line assigns 6 + 7 to `مجموع` (sum). The second prints it on a line. Save your own program as UTF‑8 with the project’s Arabic source suffix `.برهان` or the compatible `.burhan` suffix. Imports use the exact filename, including its suffix and diacritics; they do not silently fall back to other spellings. Pass the path to `./burhan` in the same way.

A second example, Qiyas, reads two premises and prints a conclusion and its proof:

```sh
./burhan 'قياس.برهان' -o qiyas
./qiyas < 'قياس.نص'
```

The conclusion is `النتيجة: سقراط فان` (Result: Socrates is mortal). The legacy example names `hello.burhan` and `qiyas.burhan` remain included and can be used instead. The Arabic names are a project convention, not a claim of system-wide file association or registered MIME types.

## What this verifies

The starter is a compiler, examples and license notices, not the full source archive. The qualification is for Linux x86‑64; a Windows/WSL run is not part of this receipt. Testing this package does not qualify WebAssembly self-rebuilds, BIOS on physical hardware, or other architectures. See [Arabic quick start](QUICKSTART_LINUX_X64.md), [target contracts](HOSTED_TARGETS.md), and [licensing](../LICENSING.md).
