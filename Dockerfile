# The panel with everything it needs, for x86-64 and ARM64. There are two images:
#
#   docker build --tag perigee .
#   docker build --tag perigee-user --target userspace .
#
# With the first one, the kernel carries the traffic. The second one contains
# programs that do so instead, for computers whose kernel cannot.
#
# Libraries are fetched first and then built without a network. Every base image
# and every program built here is tied to its exact contents.

FROM --platform=$BUILDPLATFORM node:26.14.0-trixie-slim@sha256:0266f6c9d930c7e62881a56f737231ea23fc02b0e96703da0784a09032f71389 AS interface
ADD https://registry.npmjs.org/pnpm/-/pnpm-11.29.1.tgz /tmp/pnpm.tgz
RUN echo "c13adfdbf6ba9addb9714ca4dc9538819d49c16ed3f142ff1d509c259df825378f6884aa6c673b0c67ded5d08e7ca5e052393a4d638f72ef3981472989836c73  /tmp/pnpm.tgz" | sha512sum --check --strict \
  && mkdir /opt/pnpm \
  && tar --extract --gzip --file /tmp/pnpm.tgz --directory /opt/pnpm --strip-components 1
ENV CI=true NO_COLOR=1
WORKDIR /workspace/web
COPY web/package.json web/pnpm-lock.yaml web/pnpm-workspace.yaml ./
RUN node /opt/pnpm/bin/pnpm.mjs fetch
COPY web ./
RUN --network=none node /opt/pnpm/bin/pnpm.mjs install --offline --frozen-lockfile \
  && node /opt/pnpm/bin/pnpm.mjs run build \
  && mkdir /licenses \
  && cp node_modules/svelte/LICENSE.md /licenses/svelte.txt \
  && cp node_modules/qr/LICENSE-MIT /licenses/qr.txt \
  && cp src/fonts/*.txt /licenses/

FROM --platform=$BUILDPLATFORM rust:1.98.1-alpine3.24@sha256:7cc1c22d77d9432f7fe012a70e6d3e555af54c2a6832700ed7d553f1769ae89f AS panel
ARG TARGETARCH
COPY docker/prepare-compiler docker/collect-licenses /usr/local/bin/
RUN prepare-compiler "$TARGETARCH" \
  && rustup target add "$(cat /target-processor)-unknown-linux-musl"
ENV CARGO_HOME=/registry CARGO_TARGET_DIR=/target CARGO_TERM_COLOR=never TARGET_AR=llvm-ar TARGET_CC=target-cc
WORKDIR /workspace
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN cargo fetch --locked
COPY --from=interface /workspace/web/dist web/dist
RUN --network=none target="$(cat /target-processor)-unknown-linux-musl" \
  && cargo build --frozen --release --package perigee --target "$target" \
    --config "target.$target.linker = 'target-cc'" \
  && cp "/target/$target/release/perigee" /perigee \
  && collect-licenses "$target" /licenses

FROM --platform=$BUILDPLATFORM golang:1.26-alpine3.24@sha256:331a6c8bb44067c328e5bf9b1dece056b1583432ece8f14fd160166c12fc98ef AS amnezia
ARG TARGETARCH
# Nobody can replace what a commit contains, unlike a version.
ARG DRIVER=08fe3d33bbb116be09a6183d02609311b8b0c9e8
ARG TOOLS=ee0f0a9aa34ff0a0da4b3433b9512781cfe02843
ENV GOTOOLCHAIN=local GOFLAGS=-mod=readonly CGO_ENABLED=0
COPY docker/prepare-compiler docker/collect-go-licenses /usr/local/bin/
RUN prepare-compiler "$TARGETARCH" && apk add --no-cache git make
RUN git init --quiet /driver && cd /driver \
  && git fetch --quiet --depth 1 https://github.com/amnezia-vpn/amneziawg-go.git "$DRIVER" \
  && git checkout --quiet "$DRIVER" \
  && go mod download \
  && git init --quiet /tools && cd /tools \
  && git fetch --quiet --depth 1 https://github.com/amnezia-vpn/amneziawg-tools.git "$TOOLS" \
  && git checkout --quiet "$TOOLS"
RUN --network=none cd /driver \
  && GOARCH="$TARGETARCH" go build -trimpath -o amneziawg-go . \
  && collect-go-licenses /licenses \
  && make -C /tools/src CC=target-cc

# What the panel needs around it to run a real tunnel.
FROM alpine:3.24.4@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf AS surroundings
RUN apk upgrade --no-cache \
  && apk add --no-cache \
    bash ca-certificates iproute2 iptables iptables-legacy kmod nftables tini wireguard-tools \
  && mkdir /usr/local/lib/old-iptables \
  && for name in iptables ip6tables; do for part in "" -restore -save; do \
    ln -s "/usr/sbin/$name-legacy$part" "/usr/local/lib/old-iptables/$name$part"; \
  done; done
COPY --from=amnezia /tools/src/wg /usr/bin/awg

# For the tests in tests/network. It also plays the devices.
FROM surroundings AS network-tests
RUN apk add --no-cache coreutils findutils grep iputils-ping sed util-linux wireguard-go \
  && mkdir /etc/amnezia \
  && ln -s /etc/wireguard /etc/amnezia/amneziawg
COPY --from=amnezia /driver/amneziawg-go /usr/bin/
COPY --from=amnezia --chmod=755 /tools/src/wg-quick/linux.bash /usr/bin/awg-quick

FROM surroundings AS packages
COPY docker/collect-package-licenses /usr/local/bin/
RUN apk add --no-cache wireguard-go && collect-package-licenses /licenses

FROM surroundings AS complete
LABEL org.opencontainers.image.title="Perigee" \
  org.opencontainers.image.description="A web interface for WireGuard, based on wg-easy" \
  org.opencontainers.image.licenses="AGPL-3.0-only"
COPY LICENSE /usr/share/doc/perigee/
COPY --from=interface /licenses /usr/share/doc/perigee/interface/
COPY --from=panel /licenses /usr/share/doc/perigee/panel/
COPY --from=packages /licenses /usr/share/doc/alpine/
COPY --from=amnezia /tools/COPYING /usr/share/doc/amneziawg-tools/
COPY --from=panel /perigee /usr/local/bin/
COPY docker/start docker/cli /usr/local/bin/
ENV PORT=51821
HEALTHCHECK --interval=1m --timeout=5s --retries=3 \
  CMD wg show "${WG_INTERFACE:-wg0}" public-key >/dev/null 2>&1 || awg show "${WG_INTERFACE:-wg0}" public-key >/dev/null
# Not an entry point, so commands work as with wg-easy: `docker run … cli …`
CMD ["tini", "--", "start"]

FROM complete AS userspace
RUN apk add --no-cache wireguard-go
COPY --from=amnezia /licenses /usr/share/doc/amneziawg-go/
COPY --from=amnezia /driver/amneziawg-go /usr/bin/
ENV TUNNEL_DRIVER=userspace

# The last one is what `docker build` makes if nobody chooses.
FROM complete AS kernel
ENV TUNNEL_DRIVER=kernel
