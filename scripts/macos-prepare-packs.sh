#!/usr/bin/env bash
# Prepare verified PK-Foto color profiles and prune obsolete caches on macOS after install/upgrade.
set -euo pipefail

APP_BIN="${1:-/Applications/PK-Foto.app/Contents/MacOS/pk-foto}"
if [ ! -x "$APP_BIN" ]; then
  echo "PK-Foto binary not found at: $APP_BIN" >&2
  exit 1
fi

"$APP_BIN" --prepare-packs
