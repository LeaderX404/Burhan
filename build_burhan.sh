#!/bin/sh
set -eu
cd "$(dirname "$0")"
mkdir -p build
sh scripts/stage1_image.sh examples/hello.burhan "${1:-build/hello.img}" --vga
