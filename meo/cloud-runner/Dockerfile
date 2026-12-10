# syntax=docker/dockerfile:1
# Ultra-minimal Meo AI cloud worker (`meo-runner --cloud-worker`) for `meo-core`.
# Connects outbound-only to `meo-api`; holds no Neon DB URLs, Cloudflare tokens or AI provider keys.

FROM rust:1.86-alpine AS builder
RUN apk add --no-cache musl-dev pkgconfig
WORKDIR /build
COPY meo/core-rs /build/meo/core-rs
WORKDIR /build/meo/core-rs
RUN cargo build --release --locked --bin meo-runner \
    && strip target/release/meo-runner

FROM alpine:3.21
RUN apk add --no-cache ca-certificates git ripgrep \
    && addgroup -g 10001 -S meo && adduser -u 10001 -S -G meo meo \
    && mkdir -p /tmp/meo-work && chown -R meo:meo /tmp/meo-work
COPY --from=builder /build/meo/core-rs/target/release/meo-runner /usr/local/bin/meo-runner

USER meo
ENV MEO_API_ORIGIN=https://api.meoarch.org \
    MEO_CLOUD_WORK_ROOT=/tmp/meo-work \
    MEO_POLL_INTERVAL_SECS=15

ENTRYPOINT ["/usr/local/bin/meo-runner", "--cloud-worker"]
