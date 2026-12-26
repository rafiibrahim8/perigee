# A computer whose kernel has everything that the panel can use, unlike most.
ARG BASE
FROM debian:trixie-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979 AS kernel
# Nobody can replace what a commit contains, unlike a version.
ARG MODULE=63ed35de3d3f135b17e8eae0b84949e7700303be
RUN apt-get update \
  && apt-get install --yes --no-install-recommends \
    build-essential ca-certificates git kmod linux-headers-amd64 linux-image-amd64 \
  && rm -r /var/lib/apt/lists/*
RUN release="$(ls /lib/modules)" \
  && git init --quiet /module && cd /module \
  && git fetch --quiet --depth 1 https://github.com/amnezia-vpn/amneziawg-linux-kernel-module.git "$MODULE" \
  && git checkout --quiet "$MODULE" \
  && make -C src KERNELRELEASE="$release" KERNELDIR="/lib/modules/$release/build" module \
  && install -D src/amneziawg.ko "/lib/modules/$release/updates/amneziawg.ko" \
  && rm "/lib/modules/$release/build" "/lib/modules/$release/source" \
  && depmod "$release" \
  && mkdir --parents /made/lib && cp --recursive /lib/modules /made/lib/ \
  && cp "/boot/vmlinuz-$release" /made/kernel

FROM ${BASE}
COPY --from=kernel /made/ /
COPY init test-alone /machine/
