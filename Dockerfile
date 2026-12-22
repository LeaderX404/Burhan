# Burhan seeds, QEMU, and standard file transport only; no host compiler.
FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends qemu-user qemu-system-x86 ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /workspace
COPY . .
ENTRYPOINT ["/workspace/tools/burhan", "boot-demo", "/workspace/examples/sovereign.burhan", "/workspace/burhan.img", "/usr/bin/qemu-system-i386", "--headless"]
