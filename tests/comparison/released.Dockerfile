# The released wg-easy picks legacy iptables, which newer kernels lack.
FROM ghcr.io/wg-easy/wg-easy@sha256:071f79a639e9361123a5e57733107320207b844ddbbd92dfa6962f541fe8aac8
RUN --network=none for tool in iptables ip6tables; do \
    for action in "" -save -restore; do \
      ln -sf "/usr/sbin/$tool-nft$action" "/usr/sbin/$tool$action"; \
    done; \
  done
