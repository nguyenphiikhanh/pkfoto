#!/usr/bin/env bash
# Daily atomic online SQLite backup for PK-Foto license service with 30-day retention.
set -euo pipefail

: "${PK_LICENSE_DB:?Set PK_LICENSE_DB}"
: "${PK_LICENSE_SECRET:?Set PK_LICENSE_SECRET}"
BACKUP_DIR="${PK_BACKUP_DIR:-/var/backups/pk-foto}"
RETENTION_DAYS="${PK_BACKUP_RETENTION_DAYS:-30}"
CLI_PATH="${PK_LICENSE_CLI:-/opt/pk-foto/license-service/cli.mjs}"

umask 077
mkdir -p "$BACKUP_DIR"
STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
TARGET="${BACKUP_DIR}/licenses-${STAMP}.sqlite"

node "$CLI_PATH" backup "$TARGET"
chmod 600 "$TARGET"

# Prune backups older than retention window.
find "$BACKUP_DIR" -maxdepth 1 -type f -name 'licenses-*.sqlite' -mtime "+${RETENTION_DAYS}" -delete
echo "Backup saved: $TARGET"
