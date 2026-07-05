#!/usr/bin/env bash
set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
OUT_DIR=${1:-"$ROOT/.deploy"}
STAMP=$(date +%Y%m%d-%H%M%S)
ARCHIVE="$OUT_DIR/skill-manager-src-$STAMP.tgz"

mkdir -p "$OUT_DIR"

tar \
  --exclude='.git' \
  --exclude='.ccb' \
  --exclude='.deploy' \
  --exclude='target' \
  --exclude='web/node_modules' \
  --exclude='my-registry' \
  --exclude='.DS_Store' \
  --exclude='._*' \
  -czf "$ARCHIVE" \
  -C "$(dirname "$ROOT")" \
  "$(basename "$ROOT")"

printf '%s\n' "$ARCHIVE"
