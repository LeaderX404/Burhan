#!/usr/bin/env python3
"""Reproduce the three pinned Burhan compiler seeds without Rust or Cargo."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parent.parent
TARGETS = (
    ("x86", "bin", "src/bin/bootstrap_compiler.bin", 13420,
     "51579067576d3dac2bd56b26af93d371ac822bc6a1dcd02a6c8381090e321f9f"),
    ("wasm", "wasm", "wasm/compiler.wasm", 34575,
     "6f3b25cde6a8326ad85b511573024b62a7523b402ec8078c9711313868458209"),
    ("riscv", "riscv", "riscv/compiler.riscv", 192827,
     "aba2feec400585085f6a6ebdf1a4b3a996c1833cd1724927b40d9a664480b20d"),
)


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def verify(directory):
    pins = {}
    for target, _, source, size, digest in TARGETS:
        seed = (ROOT / source).read_bytes()
        if len(seed) != size or sha256(seed) != digest:
            raise ValueError(f"{target}: البذرة المثبّتة لا تطابق الحجم والبصمة الموثّقين: {source}")
        pins[target] = seed

    commands = {
        "x86": [sys.executable, "x86/self_host_qemu.py", "verify", "--output-dir"],
        "wasm": ["node", "wasm/build.mjs", "verify"],
        "riscv": ["node", "riscv/verify.mjs", "--pinned"],
    }
    report = {"schema": "burhan.seed-proof.v1", "targets": {}}
    for target, extension, source, size, digest in TARGETS:
        out = directory / target
        subprocess.run([*commands[target], str(out)], cwd=ROOT, check=True,
                       stdout=sys.stderr, timeout=300)
        generations = []
        for number in (1, 2, 3):
            filename = f"Seed-{number}.{extension}"
            data = (out / filename).read_bytes()
            if data != pins[target]:
                raise ValueError(f"{target}: {filename} لا يطابق البذرة المثبّتة بايتًا ببايت")
            generations.append({"file": f"{target}/{filename}", "size": len(data),
                                "sha256": sha256(data)})
        report["targets"][target] = {
            "pinned_seed": source, "pinned_size": size, "pinned_sha256": digest,
            "byte_identical": True, "generations": generations,
        }
    return json.dumps(report, ensure_ascii=False, indent=2, sort_keys=True) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output-dir", type=Path, help="new directory for nine binaries and proof.json")
    args = parser.parse_args()
    output = args.output_dir
    # Never replace earlier evidence, even if it is an empty directory.
    if output is not None and (output.exists() or output.is_symlink()):
        parser.error("--output-dir must name a new directory")
    try:
        with tempfile.TemporaryDirectory(prefix="burhan-seed-proof-") as temporary:
            directory = Path(temporary)
            report = verify(directory)
            if output is not None:
                output.mkdir()
                for target, *_ in TARGETS:
                    shutil.copytree(directory / target, output / target)
                with (output / "proof.json").open("x", encoding="utf-8", newline="\n") as proof:
                    proof.write(report)
        sys.stdout.write(report)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"لم يكتمل تحقق البذور: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
