#!/usr/bin/env bash

set -euo pipefail

scripts/ensure-pebble-sdk.sh
pebble build "$@"
