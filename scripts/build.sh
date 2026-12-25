#!/usr/bin/env bash

set -euo pipefail

if [[ "${1:-}" == "--" ]]; then
  shift
fi

source "$(dirname "$0")/load-env.sh"

scripts/ensure-pebble-sdk.sh
node scripts/prepare-fixture.js
npm run -s typecheck
npm run -s build:pkjs
pebble build "$@"
