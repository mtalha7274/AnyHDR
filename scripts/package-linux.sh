#!/usr/bin/env bash
# Package the Linux tool: AnyHDR-vX.Y.Z-linux-x86_64.tar.gz
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION=$(cargo metadata --no-deps --format-version 1 | python3 -c 'import sys,json;print([p for p in json.load(sys.stdin)["packages"] if p["name"]=="anyhdr-linux"][0]["version"])')
NAME="AnyHDR-v$VERSION-linux-x86_64"
STAGE="dist/$NAME"
rm -rf "$STAGE" && mkdir -p "$STAGE"
cp target/release/anyhdr-linux "$STAGE/"
cp docs/LINUX.md "$STAGE/README.md"
cp THIRD_PARTY_NOTICES.md "$STAGE/"
tar -C dist -czf "dist/$NAME.tar.gz" "$NAME"
( cd dist && sha256sum "$NAME.tar.gz" > "$NAME.tar.gz.sha256" )
echo "Created dist/$NAME.tar.gz"
