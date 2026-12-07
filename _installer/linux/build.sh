#!/usr/bin/env bash
set -euo pipefail

DIRECTORY="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$DIRECTORY/../.." && pwd)"
TARGET=x86_64-unknown-linux-gnu
DIST="$ROOT/dist/linux"
OUTPUT="$DIST/provider-ragent-setup.sh"

printf '[INFO] Building Provider Agent\n'

cargo build --release --target "$TARGET" --target-dir "$ROOT/target" --manifest-path "$ROOT/Cargo.toml"

printf '[INFO] Creating Linux distribution\n'

mkdir -p "$DIST"

cat "$DIRECTORY/install.sh" > "$OUTPUT"

printf '\n__SERVICE_PAYLOAD__\n' >> "$OUTPUT"
base64 "$DIRECTORY/provider-ragent.service" >> "$OUTPUT"

printf '\n__AGENT_PAYLOAD__\n' >> "$OUTPUT"
base64 "$ROOT/target/$TARGET/release/provider-ragent" >> "$OUTPUT"

chmod 755 "$OUTPUT"

cp "$ROOT/agent.json" "$DIST/agent.json"

printf '[INFO] Linux package created successfully\n'

ls -lh "$DIST"