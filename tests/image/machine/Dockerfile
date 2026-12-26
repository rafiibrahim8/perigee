# An image of ours with a kernel of its own, to start it as a computer.
ARG IMAGE
FROM --platform=$BUILDPLATFORM alpine:3.24.4@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf AS kernel
ARG TARGETARCH
# Only unpacked, because its programs may not run here.
RUN case "$TARGETARCH" in amd64) processor=x86_64 ;; arm64) processor=aarch64 ;; esac \
  && apk add --no-cache kmod \
  && apk add --no-cache --no-scripts --initdb --root /unpacked --arch "$processor" \
    --keys-dir "/usr/share/apk/keys/$processor" --repositories-file /etc/apk/repositories linux-virt \
  && mkdir -p /made/lib \
  && mv /unpacked/lib/modules /made/lib/ \
  && mv /unpacked/boot/vmlinuz-virt /made/kernel \
  && depmod --basedir /made "$(ls /made/lib/modules)"

FROM ${IMAGE}
RUN apk add --no-cache curl
COPY --from=kernel /made/ /
COPY init /machine/
# A computer does not know the settings of an image.
RUN echo "export PORT=$PORT TUNNEL_DRIVER=$TUNNEL_DRIVER" >/machine/settings
