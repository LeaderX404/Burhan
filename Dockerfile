# Burhan seeds, QEMU, and standard file transport only; no host compiler.
FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends qemu-user qemu-system-x86 ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /workspace
COPY . .
ENV BURHAN_QEMU_HEADLESS=1
ENTRYPOINT ["/bin/sh", "/workspace/build_and_run.sh"]
