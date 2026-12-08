#!/usr/bin/env bash
set -euo pipefail

INSTALLER="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$INSTALLER/../.." && pwd)"
TARGET="x86_64-unknown-linux-gnu"
DIST="$ROOT/dist/linux"

umask 077

echo "[INFO] Checking build platform"

if [[ "$(uname -s)" != "Linux" || "$(uname -m)" != "x86_64" ]]; then
    echo "[ERROR] Linux x86_64 is required"
    exit 1
fi

echo "[INFO] Building Provider Agent"

cargo build --release --target "$TARGET" --target-dir "$ROOT/target" --manifest-path "$ROOT/Cargo.toml"

echo "[INFO] Building Linux Installer"

cargo build --release --target "$TARGET" --target-dir "$INSTALLER/target" --manifest-path "$INSTALLER/Cargo.toml"

echo "[INFO] Preparing distribution"

mkdir -p "$DIST"

install -m 755 "$INSTALLER/target/$TARGET/release/provider-ragent-setup" "$DIST/provider-ragent-setup"
install -m 600 "$ROOT/agent.json" "$DIST/agent.json"

echo "[INFO] Linux package created successfully"

ls -lh "$DIST"