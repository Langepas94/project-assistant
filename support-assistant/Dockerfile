FROM rust:1.88-bookworm AS builder
WORKDIR /build
COPY Cargo.toml Cargo.lock* ./
COPY src ./src
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
RUN useradd --create-home --uid 10001 support
WORKDIR /app
COPY --from=builder /build/target/release/support-assistant /usr/local/bin/support-assistant
COPY knowledge ./knowledge
COPY data ./data
USER support
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/support-assistant"]
