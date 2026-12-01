# syntax=docker/dockerfile:1

# ---- Build stage -----------------------------------------------------------
# The Alpine Rust image targets musl, so the result is a fully static binary:
# no libc, no OpenSSL, no CA bundle and no async runtime at runtime.
FROM rust:1.90-alpine AS builder

RUN apk add --no-cache build-base

WORKDIR /app

# Build the dependency graph first so source-only changes reuse this layer.
COPY Cargo.toml Cargo.lock ./
RUN mkdir -p src \
    && printf 'fn main() {}\n' > src/main.rs \
    && printf '// dependency cache shim\n' > src/lib.rs \
    && cargo build --release --locked \
    && rm -rf src

COPY src ./src
# Docker preserves the mtimes of copied files, which can be older than the
# dummy artifacts produced by the dependency-cache layer.  Refresh the source
# timestamps so Cargo rebuilds the crate (dependencies stay cached).
RUN find src -type f -exec touch {} + \
    && cargo build --release --locked \
    && strip target/release/oiwa

# ---- Runtime stage ---------------------------------------------------------
# `scratch` keeps the image at roughly the size of the stripped binary.  TLS
# roots are compiled in (webpki-roots) and logs go to stderr, so nothing else
# is needed.  Docker injects /etc/resolv.conf for DNS.
FROM scratch

LABEL org.opencontainers.image.title="OiWA" \
      org.opencontainers.image.description="Telegram bot that converts a phone number into a direct WhatsApp chat link" \
      org.opencontainers.image.licenses="GPL-3.0-only" \
      org.opencontainers.image.source="https://github.com/amr3k/OiWA-rs"

COPY --from=builder /app/target/release/oiwa /oiwa

# Never run a network-facing process as root.
USER 1000:1000

ENTRYPOINT ["/oiwa"]
