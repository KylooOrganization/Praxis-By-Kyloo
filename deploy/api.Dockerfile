# syntax=docker/dockerfile:1
#
# Imagen de la API de Praxis (un solo binario de Rust). Contexto: la raíz del repositorio.

FROM rust:1-slim-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config libssl-dev && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates crates
RUN cargo build --release -p praxis-api

FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libssl3 && rm -rf /var/lib/apt/lists/*
RUN useradd --system --uid 10001 praxis
COPY --from=build /src/target/release/praxis /usr/local/bin/praxis
USER praxis
EXPOSE 8080
CMD ["praxis"]
