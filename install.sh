#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

PREFIX="${PREFIX:-$HOME/.local}"
DO_AUTOSTART=1
DO_START=1

usage() {
    cat <<EOF
Install clio for the current user (no sudo).

Usage: ./install.sh [options]

Options:
  --prefix DIR      install under DIR (default: \$HOME/.local)
  --no-autostart    do not enable login autostart
  --no-start        do not start the daemon after installing
  -h, --help        show this help

Files installed on macOS:
  ~/Applications/Clio.app
  PREFIX/bin/clio (link into Clio.app)

Files installed on Linux:
  PREFIX/bin/clio
  PREFIX/share/applications/clio.desktop
  PREFIX/share/icons/hicolor/{scalable,16x16..512x512}/apps/clio.*
  ~/.config/systemd/user/clio.service
EOF
}

while [ $# -gt 0 ]; do
    case "$1" in
        --prefix)
            shift
            [ $# -gt 0 ] || { echo "--prefix needs a directory" >&2; exit 2; }
            PREFIX="$1"
            ;;
        --prefix=*)
            PREFIX="${1#--prefix=}"
            ;;
        --no-autostart)
            DO_AUTOSTART=0
            ;;
        --no-start)
            DO_START=0
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "unknown option: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
    shift
done

if [ "$(uname -s)" = Darwin ]; then
    exec ./packaging/macos/install.sh "$PREFIX" "$DO_AUTOSTART" "$DO_START"
fi

if [ "$PREFIX" = "$HOME/.local" ] && ! command -v cargo >/dev/null 2>&1; then
    echo "cargo is required to build clio" >&2
    exit 1
fi

echo "Building release binary..."
cargo build --release

BIN="$PREFIX/bin/clio"
echo "Installing $BIN"
install -Dm755 target/release/clio "$BIN"

install -Dm644 assets/clio.svg "$PREFIX/share/icons/hicolor/scalable/apps/clio.svg"
for size in 16 24 32 48 64 128 256 512; do
    install -Dm644 "assets/icons/$size.png" \
        "$PREFIX/share/icons/hicolor/${size}x${size}/apps/clio.png"
done
mkdir -p "$PREFIX/share/applications"
sed "s|^Exec=.*|Exec=$BIN start|" packaging/clio.desktop \
    > "$PREFIX/share/applications/clio.desktop"

UNIT_DIR="$HOME/.config/systemd/user"
mkdir -p "$UNIT_DIR"
sed "s|^ExecStart=.*|ExecStart=$BIN daemon|" packaging/clio.service > "$UNIT_DIR/clio.service"

if command -v systemctl >/dev/null 2>&1; then
    systemctl --user daemon-reload 2>/dev/null || true
fi

if [ "$DO_AUTOSTART" = 1 ]; then
    "$BIN" autostart on
fi

if [ "$DO_START" = 1 ]; then
    "$BIN" start
fi

cat <<EOF

clio installed.

  binary:     $BIN
  autostart:  $([ "$DO_AUTOSTART" = 1 ] && echo enabled || echo disabled)
  tray:       visible if the AppIndicator extension is enabled

If $PREFIX/bin is not in PATH, add it:

  export PATH="$PREFIX/bin:\$PATH"

Or use the systemd user service instead of autostart:

  systemctl --user enable --now clio

Uninstall with: ./uninstall.sh --prefix "$PREFIX"
EOF
