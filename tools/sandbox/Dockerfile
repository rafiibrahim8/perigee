FROM rust:1.98.1-alpine3.24@sha256:7cc1c22d77d9432f7fe012a70e6d3e555af54c2a6832700ed7d553f1769ae89f AS base
RUN rustup component add clippy rustfmt \
  && mkdir -m 0777 /registry /target
ENV CARGO_HOME=/registry CARGO_TARGET_DIR=/target CARGO_TERM_COLOR=never
WORKDIR /workspace

FROM base AS audit-build
ADD --checksum=sha256:39c10a2c29076ff15e0d74433ec96de99e81b24b8d96d1d45dd9cea2b6cfd506 \
  https://static.crates.io/crates/cargo-deny/cargo-deny-0.22.3.crate /tmp/cargo-deny.crate
RUN tar -xzf /tmp/cargo-deny.crate -C /tmp \
  && cargo fetch --locked --manifest-path /tmp/cargo-deny-0.22.3/Cargo.toml
RUN --network=none cargo install --frozen --root /opt/audit --path /tmp/cargo-deny-0.22.3

FROM base AS audit
RUN apk add --no-cache git
RUN mkdir -m 0777 /advisories
COPY --from=audit-build /opt/audit/bin/cargo-deny /usr/local/bin/
COPY refresh-advisories /usr/local/bin/

FROM base AS default
