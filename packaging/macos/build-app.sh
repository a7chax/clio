#!/usr/bin/env bash
# Builds dist/Clio.app for this Mac's architecture. Ad-hoc signed, not notarized.
set -euo pipefail

cd "$(dirname "$0")/../.."

[ "$(uname -s)" = Darwin ] || { echo "Clio.app can only be built on macOS" >&2; exit 1; }
command -v cargo >/dev/null 2>&1 || { echo "cargo is required to build clio" >&2; exit 1; }

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
APP="dist/Clio.app"
ICONS="dist/clio.iconset"
trap 'rm -rf "$ICONS"' EXIT

export MACOSX_DEPLOYMENT_TARGET=11.0
cargo build --release

rm -rf "$APP" "$ICONS"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$ICONS"
install -m 755 "${CARGO_TARGET_DIR:-target}/release/clio" "$APP/Contents/MacOS/clio"
strip "$APP/Contents/MacOS/clio"
sed "s/@VERSION@/$VERSION/" packaging/macos/Info.plist > "$APP/Contents/Info.plist"

for size in 16 32 128 256 512; do
    cp "assets/icons/$size.png" "$ICONS/icon_${size}x${size}.png"
done
cp assets/icons/32.png "$ICONS/icon_16x16@2x.png"
cp assets/icons/64.png "$ICONS/icon_32x32@2x.png"
cp assets/icons/256.png "$ICONS/icon_128x128@2x.png"
cp assets/icons/512.png "$ICONS/icon_256x256@2x.png"
iconutil -c icns "$ICONS" -o "$APP/Contents/Resources/clio.icns"

codesign --force --sign - "$APP"
echo "Built $APP ($VERSION)"
