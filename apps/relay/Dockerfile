FROM rust:1.89-bookworm AS builder

WORKDIR /usr/src/tetherpane
COPY Cargo.toml Cargo.lock ./
COPY crates/protocol ./crates/protocol
COPY apps/relay ./apps/relay
COPY apps/host-windows ./apps/host-windows
RUN cargo build --locked --release -p tetherpane-relay

FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
RUN useradd -m -u 10001 relayuser

COPY --from=builder /usr/src/tetherpane/target/release/tetherpane-relay /usr/local/bin/tetherpane-relay

USER relayuser
ENV RELAY_BIND=0.0.0.0:8080
EXPOSE 8080

CMD ["/usr/local/bin/tetherpane-relay"]
