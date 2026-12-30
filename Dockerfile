FROM rust:1.100.0-bookworm AS tools

ARG CARGO_BUILD_JOBS=2
ENV CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS}
RUN apt-get update && apt-get install -y --no-install-recommends clang libssl-dev pkg-config curl ca-certificates \
    && rm -rf /var/lib/apt/lists/*
RUN rustup target add wasm32-unknown-unknown \
    && cargo install cargo-leptos --version 0.3.7 --locked

# Release binaries of wasm-bindgen require a newer glibc than Bookworm ships.
FROM rust:1.100.0-trixie AS build
ARG CARGO_BUILD_JOBS=2
ENV CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS}
COPY --from=tools /usr/local/cargo/bin/cargo-leptos /usr/local/cargo/bin/cargo-leptos
RUN rustup target add wasm32-unknown-unknown && cargo leptos --version

WORKDIR /app
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY src ./src
COPY style ./style
COPY public ./public
COPY assets/dictionaries ./assets/dictionaries
RUN cargo leptos build --release --lib-cargo-args=--locked --bin-cargo-args=--locked \
    && strip --strip-unneeded target/release/english_hat \
    && test -s target/site/pkg/english_hat.wasm \
    && test -s target/site/pkg/english_hat.js \
    && test -s target/site/pkg/english_hat.css \
    && test -s target/site/favicon.ico \
    && test -s target/site/hat-icon.png \
    && test -s target/site/hat-portrait.webp

FROM debian:trixie-slim AS healthcheck

RUN apt-get update && apt-get install -y --no-install-recommends busybox-static \
    && rm -rf /var/lib/apt/lists/*

FROM gcr.io/distroless/cc-debian13:nonroot

LABEL org.opencontainers.image.source="https://github.com/Sattukkum/english_hat" \
      org.opencontainers.image.title="The Hat" \
      com.tiersall.the-hat.image="production"

WORKDIR /app
COPY --from=build /app/target/release/english_hat ./english_hat
COPY --from=build /app/target/site ./site
COPY --from=healthcheck /bin/busybox /bin/busybox
COPY LICENSE docs/DICTIONARY.md /app/licenses/

ENV LEPTOS_SITE_ADDR=0.0.0.0:3000 \
    LEPTOS_SITE_ROOT=/app/site \
    LEPTOS_OUTPUT_NAME=english_hat \
    LEPTOS_SITE_PKG_DIR=pkg
USER 65532:65532
EXPOSE 3000
ENTRYPOINT ["/app/english_hat"]
