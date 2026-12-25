#!/usr/bin/env bash

set -euo pipefail

# Build the app with sample data, run it in the emulator and save a screenshot.
# FIXTURE= (empty) uses live weather instead.

source "$(dirname "$0")/load-env.sh"

export FIXTURE="${FIXTURE-readme}"
# The emulator ignores daylight saving on the fixture's date, which would shift
# its times by an hour.
export TZ=UTC
emulator="${PEBBLE_EMULATOR:-emery}"
output="build/preview.png"

scripts/build.sh
# Leave the tracked fixture module as it was.
FIXTURE= node scripts/prepare-fixture.js

pebble kill
pebble wipe
# The first install on a booting emulator often does not launch the app.
pebble install --emulator "$emulator"
sleep 6
pebble install --emulator "$emulator"
sleep 8
pebble screenshot --emulator "$emulator" --no-open "$output"

echo "Saved $output. The emulator is still running; stop it with 'make kill'."
if command -v open >/dev/null; then
  open "$output"
fi
