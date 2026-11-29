FROM rust:1.85-bookworm AS builder

WORKDIR /usr/src/stagedesk
COPY Cargo.toml ./
COPY crates/protocol ./crates/protocol
COPY apps/relay ./apps/relay

# Build only the stateless relay binary (with minimal workspace override for Docker context)
RUN printf '[workspace]\nresolver = "2"\nmembers = ["crates/protocol", "apps/relay"]\n' > Cargo.toml.docker && \
    awk '/^\[workspace\.package\]/,0' Cargo.toml >> Cargo.toml.docker && \
    mv Cargo.toml.docker Cargo.toml && \
    cargo build --release -p stagedesk-relay

FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
RUN useradd -m -u 10001 relayuser

COPY --from=builder /usr/src/stagedesk/target/release/stagedesk-relay /usr/local/bin/stagedesk-relay

USER relayuser
ENV RELAY_BIND=0.0.0.0:8080
EXPOSE 8080

CMD ["/usr/local/bin/stagedesk-relay"]
