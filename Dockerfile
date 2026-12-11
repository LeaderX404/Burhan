# Complete Rust toolchain for building and testing Burhan.
# Build from the repository root:
#   docker build -t burhan-rust .
# Run the default logic-engine demo:
#   docker run --rm burhan-rust
# Run the Arabic assembler demo:
#   docker run --rm burhan-rust cargo run -- asm

FROM rust:latest

WORKDIR /workspace

ENV CARGO_TERM_COLOR=always

COPY Cargo.toml ./
COPY src ./src

# The default container action runs the existing logic-engine demo.
CMD ["cargo", "run"]
