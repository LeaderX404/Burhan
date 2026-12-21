#!/bin/sh
# Run the CLI through Linux's own ELF loader in a minimal, offline x86 VM.
set -eu
if [ "$#" -ne 2 ] || [ ! -r "$1" ] || [ ! -r "$2" ]; then
    echo 'Usage: sh tests/reference/linux/x86/verify-guest.sh BZIMAGE STATIC_BUSYBOX' >&2
    exit 2
fi
here=$(CDPATH='' cd -P "$(dirname "$0")" && pwd)
root=$(CDPATH='' cd -P "$here/../../../.." && pwd)
here="$root/linux/x86"
(cd "$here" && sha256sum -c SHA256SUMS)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
fs="$work/fs"
mkdir -p "$fs/bin" "$fs/alone" "$fs/dev" "$fs/proc" \
    "$fs/proof/apps/lib" "$fs/proof/linux/x86"
install -m755 "$2" "$fs/bin/busybox"
ln -s busybox "$fs/bin/sh"
cp -L "$root/seed1" "$fs/alone/seed1"
cmp "$here/seed1" "$fs/alone/seed1"
printf 'اطبع_سطر "برهان 🌍"\n' > "$fs/alone/foo.burhan"
printf 'برهان 🌍\n' > "$fs/expected"
cp "$root/apps/compiler.burhan" "$fs/proof/apps/"
for lib in text csv money istidlal; do
    cp "$root/apps/lib/$lib.burhan" "$fs/proof/apps/lib/"
done
for src in compiler_linux bindings link_seed seed_cli link_core core runtime; do
    cp "$here/$src.burhan" "$fs/proof/linux/x86/"
done
cat > "$fs/init" <<'GUEST'
#!/bin/sh
set -eu
export PATH=/not-present
/bin/busybox mount -t devtmpfs devtmpfs /dev
/bin/busybox mount -t proc proc /proc
/bin/busybox uname -a
set -x
cd /alone
/bin/busybox ls
./seed1 foo.burhan
./foo.i386 > /actual
/bin/busybox cmp /actual /expected
/bin/busybox cat /actual
cd /proof
/alone/seed1 linux/x86/link_seed.burhan link
/alone/seed1 linux/x86/link_core.burhan link-core
./link-core . > core.burhan
/alone/seed1 core.burhan core
./core < linux/x86/runtime.burhan > runtime.hex
./link . runtime.hex > compiler.burhan
/alone/seed1 compiler.burhan seed2
./seed2 core.burhan core2
./core2 < linux/x86/runtime.burhan > runtime2.hex
/bin/busybox cmp runtime.hex runtime2.hex
./link . runtime2.hex > compiler2.burhan
./seed2 compiler2.burhan seed3
/bin/busybox cmp /alone/seed1 seed2
/bin/busybox cmp seed2 seed3
/bin/busybox sha256sum /alone/seed1 seed2 seed3
./seed3 /alone/foo.burhan -o third
/bin/busybox cmp /alone/foo.i386 third
./third
echo BURHAN_GUEST_PASS
/bin/busybox poweroff -f
GUEST
chmod 755 "$fs/init"
(cd "$fs" && find . -print0 | cpio --quiet -0 -o -H newc --owner=0:0) > "$work/initrd"
status=0
timeout 240 qemu-system-x86_64 -accel tcg -cpu max -m 384 -nodefaults \
    -no-reboot -display none -serial stdio -nic none -kernel "$1" -initrd "$work/initrd" \
    -append 'console=ttyS0 quiet panic=1 ia32_emulation=1' > "$work/log" 2>&1 || status=$?
cat "$work/log"
[ "$status" -eq 0 ] && tr -d '\r' < "$work/log" | grep -qx BURHAN_GUEST_PASS
