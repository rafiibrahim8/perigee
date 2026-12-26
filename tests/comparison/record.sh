#!/usr/bin/env bash
# Records the original's answers. The container has no network access.
# Without arguments it records everything, otherwise only the matching files.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
original="$here/../../reference/wg-easy/src"

answers="$(mktemp --directory)"
trap 'rm -r "$answers"' EXIT

specs=()
for spec in "$here"/*.spec.ts; do
  specs+=(--volume "$spec:/app/test/unit/$(basename "$spec"):ro")
done

docker run --rm --init --network none \
  --user "$(id -u):$(id -g)" \
  --read-only --tmpfs /tmp:mode=1777 --tmpfs /app/node_modules/.vite-temp:mode=1777 \
  --cap-drop ALL --security-opt no-new-privileges \
  --memory 4g --pids-limit 512 \
  --env HOME=/tmp \
  --volume "$original/vitest.config.ts:/app/vitest.config.ts:ro" \
  "${specs[@]}" \
  --volume "$answers:/recorded" \
  wg-easy-reference-source:4141629 \
  node node_modules/vitest/vitest.mjs run --project unit --coverage.enabled=false "$@"

for name in addresses client-list configurations forms recognition routing-tables subnets upgrades; do
  [[ -f "$answers/$name.json" ]] || continue
  install --mode=644 "$answers/$name.json" "$here/recorded/$name.json"
done
