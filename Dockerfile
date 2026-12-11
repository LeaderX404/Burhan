# Rust, Cargo, QEMU and VNC for the Burhan bare-metal image.
#
# Build:
#   docker build -t burhan-os .
#
# Run (QEMU display is exposed through VNC on localhost:5901):
#   docker run --rm -it -p 127.0.0.1:5901:5901 burhan-os
#
# The container runs cargo check, cargo test, builds burhan.img,
# verifies the boot signature and starts QEMU.

FROM rust:slim

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        ca-certificates \
        qemu-system-x86 \
        qemu-utils \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /workspace
COPY . .

ENV CARGO_TERM_COLOR=always
ENV BURHAN_QEMU_HEADLESS=1
ENV BURHAN_QEMU_VNC_HOST=0.0.0.0

EXPOSE 5901
ENTRYPOINT ["/bin/sh", "/workspace/build_and_run.sh"]
