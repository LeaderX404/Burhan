#!/bin/sh
set -e
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
output=$1
shift
[ "$#" -ne 0 ] || set -- "$here/svc.c" "$here/values.c"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT HUP INT TERM
cc=$RV_CC
ld=$RV_LD
copy=$RV_OBJCOPY
[ -n "$cc" ] || cc=riscv64-unknown-elf-gcc
[ -n "$ld" ] || ld=riscv64-unknown-elf-ld
[ -n "$copy" ] || copy=riscv64-unknown-elf-objcopy
flags=$RV_ARCH_FLAGS
[ -n "$flags" ] || flags='-march=rv32i -mabi=ilp32'
i=0
for input in "$here/entry.S" "$here/entry.c" "$@"; do
    "$cc" $flags -msmall-data-limit=0 -mno-relax -O2 -ffreestanding -fno-builtin \
      -fno-stack-protector -fno-pic -fno-pie -fno-unwind-tables \
      -fno-asynchronous-unwind-tables -c "$input" -o "$tmp/$i.o"
    i=$((i + 1))
done
if [ -n "$RV_LINK_INPUTS" ]; then
    # Optional caller-specified native support archives.
    set -- $RV_LINK_INPUTS
else
    set -- "$("$cc" $flags -print-libgcc-file-name)"
fi
"$ld" -m elf32lriscv --no-relax -T "$here/layout.ld" -o "$tmp/runtime.elf" "$tmp"/*.o "$@"
"$copy" -O binary "$tmp/runtime.elf" "$output"
