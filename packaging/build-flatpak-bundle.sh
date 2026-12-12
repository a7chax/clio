#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

VERSION="$(awk -F'"' '/^version = /{print $2; exit}' Cargo.toml)"
USER_REPO="${FLATPAK_USER_DIR:-$HOME/.local/share/flatpak}/repo"
OUT="dist/clio_${VERSION}.flatpak"

if ! command -v flatpak >/dev/null 2>&1; then
    echo "flatpak is required" >&2
    exit 1
fi

if ! flatpak info org.flatpak.Builder >/dev/null 2>&1; then
    echo "org.flatpak.Builder is required. Install it with:" >&2
    echo "  flatpak install -y flathub org.flatpak.Builder" >&2
    exit 1
fi

flatpak run org.flatpak.Builder --user --install --force-clean \
    --disable-rofiles-fuse build-dir-flatpak-bundle \
    flatpak/io.github.a7chax.clio.json

mkdir -p dist
flatpak build-bundle "$USER_REPO" "$OUT" io.github.a7chax.clio master

echo
echo "Built: $OUT"
ls -lh "$OUT"
echo
echo "Install with:"
echo "  flatpak install --user \"$OUT\""
