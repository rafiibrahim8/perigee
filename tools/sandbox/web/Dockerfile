FROM node:26.14.0-trixie-slim@sha256:0266f6c9d930c7e62881a56f737231ea23fc02b0e96703da0784a09032f71389 AS default
ADD https://registry.npmjs.org/pnpm/-/pnpm-11.29.1.tgz /tmp/pnpm.tgz
RUN echo "c13adfdbf6ba9addb9714ca4dc9538819d49c16ed3f142ff1d509c259df825378f6884aa6c673b0c67ded5d08e7ca5e052393a4d638f72ef3981472989836c73  /tmp/pnpm.tgz" | sha512sum --check --strict \
  && mkdir /opt/pnpm \
  && tar --extract --gzip --file /tmp/pnpm.tgz --directory /opt/pnpm --strip-components 1 \
  && rm /tmp/pnpm.tgz \
  && ln --symbolic /opt/pnpm/bin/pnpm.mjs /usr/local/bin/pnpm \
  && chmod +x /opt/pnpm/bin/pnpm.mjs \
  && mkdir --mode=0777 /store /modules
ENV HOME=/tmp CI=true NO_COLOR=1
WORKDIR /workspace/web
