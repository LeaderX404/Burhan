#!/usr/bin/env python3
"""First-generation linker only; native compiler emits the same ELF directly."""
import argparse
from pathlib import Path
import struct

BASE = 0x10000
ENTRY = 0x11000
TRAMPOLINE = 0x11010
APP = 0x30000
ARENA = 0x400000
ARENA_SIZE = 0x4000000
PREFIX_SIZE = APP - BASE
BOOT_OFFSET = ENTRY - BASE
APP_MAGIC = 0x31565242

def elf_header(filesize: int) -> bytes:
    ident = bytes.fromhex("7f454c46010101000000000000000000")
    header = struct.pack("<16sHHIIIIIHHHHHH", ident, 2, 243, 1, ENTRY, 52, 0, 0, 52, 32, 2, 0, 0, 0)
    rx = struct.pack("<8I", 1, 0, BASE, BASE, filesize, filesize, 5, 4096)
    bss = struct.pack("<8I", 1, 0, ARENA, ARENA, 0, ARENA_SIZE, 6, 4096)
    return header + rx + bss

def template(runtime: bytes) -> bytes:
    if len(runtime) < 20 or len(runtime) > PREFIX_SIZE - BOOT_OFFSET:
        raise ValueError("invalid RV32I runtime length")
    return (elf_header(0).ljust(BOOT_OFFSET, b"\0") + runtime).ljust(PREFIX_SIZE, b"\0")

def pack(prefix: bytes, code: bytes, metadata: bytes, compiler_mode: bool = False) -> bytes:
    if len(prefix) != PREFIX_SIZE or not prefix.startswith(elf_header(0)):
        raise ValueError("invalid runtime ELF template")
    if not code or len(code) % 4 or len(code) + len(metadata) > ARENA - APP - 16:
        raise ValueError("invalid RV32I application size")
    header = struct.pack("<4I", APP_MAGIC, int(compiler_mode), len(code), len(metadata))
    final_header = elf_header(PREFIX_SIZE + len(header) + len(code) + len(metadata))
    return final_header + prefix[len(final_header):] + header + code + metadata

def unpack_transport(record: bytes) -> tuple[bool, bytes, bytes]:
    fields = record.split(b"\n", 2)
    if len(fields) != 3 or fields[0] not in (b"0", b"1"):
        raise ValueError("invalid RV32I compiler mode line")
    if any(c not in b"0123456789abcdefABCDEF" for c in fields[1]):
        raise ValueError("invalid RV32I hex line")
    return fields[0] == b"1", bytes.fromhex(fields[1].decode("ascii")), fields[2]

def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="mode", required=True)
    new = sub.add_parser("template")
    new.add_argument("runtime", type=Path)
    new.add_argument("output", type=Path)
    app = sub.add_parser("pack")
    app.add_argument("template", type=Path)
    app.add_argument("code", type=Path)
    app.add_argument("constants", type=Path)
    app.add_argument("output", type=Path)
    app.add_argument("--compiler", action="store_true")
    transport = sub.add_parser("transport")
    transport.add_argument("template", type=Path)
    transport.add_argument("transport", type=Path)
    transport.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        if args.mode == "template":
            data = template(args.runtime.read_bytes())
        else:
            if args.mode == "transport":
                capture, code, metadata = unpack_transport(args.transport.read_bytes())
            else:
                capture, code, metadata = args.compiler, args.code.read_bytes(), args.constants.read_bytes()
            data = pack(args.template.read_bytes(), code, metadata, capture)
        args.output.write_bytes(data)
        if args.mode != "template":
            args.output.chmod(0o755)
    except (OSError, ValueError) as error:
        parser.error(str(error))

if __name__ == "__main__":
    main()
