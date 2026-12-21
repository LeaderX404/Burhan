#!/bin/sh
# Generate the bootable compiler disk from the self-hosted Stage-1 seed.
set -eu
cd "$(dirname "$0")"
sh scripts/stage1_image.sh compiler.burhan "${1:-compiler.img}" --compile
