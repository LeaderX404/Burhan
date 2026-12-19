#!/usr/bin/env python3
"""Independent Stage-1 x86 runner from the pinned seed: GNU binutils + QEMU."""
import argparse
from hashlib import sha256
import os
from pathlib import Path
import struct
import subprocess
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
MAX_SOURCE = 0x2FFFF
MAX_OUTPUT = 0x2FFFC
RESULT = struct.Struct("<5I")
MAGIC = 0x31485242
PINNED = "51579067576d3dac2bd56b26af93d371ac822bc6a1dcd02a6c8381090e321f9f"


class Stage1Error(ValueError):
    def __init__(self, status, offset, code):
        self.status, self.offset, self.code = status, offset, code
        super().__init__(f"رفض مترجم برهان المصدر عند البايت {offset} (الحالة {status}، الرمز {code}).")


def check_payload(data):
    if not 2 <= len(data) <= MAX_OUTPUT or not data.endswith(b"\xcd\x20"):
        raise ValueError("حمولة x86 خارج الحدود أو لا تنتهي بـ INT 20h.")


def run_stage1(seed, source):
    check_payload(seed)
    if not 1 <= len(source) <= MAX_SOURCE or b"\0" in source:
        raise ValueError("مصدر Stage-1 فارغ أو أكبر من نافذة الإدخال أو يحتوي على NUL.")
    with TemporaryDirectory(prefix="burhan-qemu-x86-") as temp:
        work = Path(temp)
        (work / "source.burhan").write_bytes(source)
        (work / "seed.bin").write_bytes(seed)
        subprocess.run([os.environ.get("X86_AS", "as"), "--32", "--fatal-warnings",
                        "-o", "host.o", str(HERE / "stage1-multiboot.S")],
                       cwd=work, check=True, timeout=10)
        subprocess.run([os.environ.get("X86_LD", "ld"), "-m", "elf_i386", "-T",
                        str(HERE / "stage1-multiboot.ld"), "-o", "host.elf", "host.o"],
                       cwd=work, check=True, timeout=10)
        command = [
            os.environ.get("QEMU_SYSTEM_I386", "qemu-system-i386"), "-machine", "pc,accel=tcg",
            "-m", "32M", "-nodefaults", "-nic", "none", "-display", "none", "-no-reboot",
            "-debugcon", "stdio", "-device", "isa-debug-exit,iobase=0xf4,iosize=0x04",
            "-kernel", "host.elf",
        ]
        result = subprocess.run(command, cwd=work, capture_output=True, timeout=25)

    if result.returncode not in (33, 35) or len(result.stdout) < RESULT.size:
        stderr = result.stderr.decode("utf-8", errors="replace").strip()
        raise ValueError(f"مضيف QEMU لم يرجع نتيجة Stage-1 مكتملة (exit={result.returncode}). {stderr}")
    magic, status, length, offset, code = RESULT.unpack_from(result.stdout)
    data = result.stdout[RESULT.size:]
    if magic != MAGIC or length != len(data):
        raise ValueError("كتلة نتيجة Stage-1 لا تطابق البايتات المستلمة.")
    if result.returncode == 35 and status in (2, 3) and length == 0 and offset <= len(source) and code:
        raise Stage1Error(status, offset, code)
    if (result.returncode, status, offset, code) != (33, 1, 0xFFFFFFFF, 0):
        raise ValueError("حقول نتيجة Stage-1 غير متسقة.")
    check_payload(data)
    return data


def load_seed():
    result = (ROOT / "src/bin/bootstrap_compiler.bin").read_bytes()
    if sha256(result).hexdigest() != PINNED:
        raise ValueError("بصمة بذرة x86 الأولى لا تطابق الإصدار المثبّت.")
    return result


def read_source(path):
    with path.open("rb") as source:
        return source.read(MAX_SOURCE + 1)


def verify(seed1, directory):
    source = read_source(ROOT / "compiler.burhan")
    seed2 = run_stage1(seed1, source)
    if seed1 != seed2:
        raise ValueError("أوقف الفحص: Seed-2 لا تطابق Seed-1؛ لم تُشغَّل البذرة المختلفة.")
    seed3 = run_stage1(seed2, source)
    if seed2 != seed3:
        raise ValueError("بذرة x86 الثالثة لا تطابق الثانية.")
    text = "سيادة"
    probe = f'احمل 5 في المسجل_الأول\nاطبع "{text}"\n'.encode()
    wanted = bytes.fromhex("b8 05 00 00 00") + b"".join(bytes((0xb2, v, 0xcd, 0x30))
                    for v in text.encode()) + b"\xcd\x20"
    if run_stage1(seed3, probe) != wanted:
        raise ValueError("مخرجات تعليمات الفحص لا تطابق MOV وINT المتوقعين.")
    prefix = "احمل 5 في المسجل_الأول\n".encode()
    try:
        run_stage1(seed3, prefix + "مجهول\n".encode())
    except Stage1Error as error:
        if (error.status, error.offset, error.code) != (2, len(prefix), 1):
            raise
    else:
        raise ValueError("قُبل أمر مجهول عوضًا عن رفضه.")
    if directory is not None:
        # A new directory prevents replacement of any previous evidence.
        directory.mkdir()
        for number, seed in enumerate((seed1, seed2, seed3), 1):
            (directory / f"Seed-{number}.bin").write_bytes(seed)
    print(f"x86/QEMU (no Rust): Seed-1 == Seed-2 == Seed-3 ({len(seed1)} bytes)")
    print(f"SHA-256: {sha256(seed3).hexdigest()}")
    print("x86/QEMU: UTF-8 print instructions match; invalid Arabic source rejected.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="mode", required=True)
    check = modes.add_parser("verify")
    check.add_argument("--output-dir", type=Path, help="create this new directory for the three seeds")
    compile_cmd = modes.add_parser("compile")
    compile_cmd.add_argument("source", type=Path)
    compile_cmd.add_argument("output", type=Path, help="new raw x86 file (never overwritten)")
    args = parser.parse_args()
    try:
        seed1 = load_seed()
        if args.mode == "verify":
            verify(seed1, args.output_dir)
        else:
            code = run_stage1(seed1, read_source(args.source))
            with args.output.open("xb") as output:
                output.write(code)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
