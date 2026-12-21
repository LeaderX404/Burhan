#!/bin/sh
# Native Stage-1 build without installing a compiler or invoking Rust/Cargo.
set -eu
cd "$(dirname "$0")"
image=${BURHAN_IMAGE:-burhan.img}
sh scripts/stage1_image.sh examples/sovereign.burhan "$image" --vga
if [ "${BURHAN_BUILD_ONLY:-0}" = 1 ]; then
    exit 0
fi
qemu=${QEMU_SYSTEM_I386:-qemu-system-i386}
if [ "${BURHAN_QEMU_HEADLESS:-0}" = 1 ]; then
    exec "$qemu" -drive format=raw,file="$image",if=ide,index=0 -boot c -m 64M -no-reboot -no-shutdown -display none -vnc 127.0.0.1:1
fi
exec "$qemu" -drive format=raw,file="$image",if=ide,index=0 -boot c -m 64M -no-reboot -no-shutdown
