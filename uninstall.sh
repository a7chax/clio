#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

PREFIX="${PREFIX:-$HOME/.local}"
PURGE=0

usage() {
    cat <<EOF
Remove a user install created by install.sh.

Usage: ./uninstall.sh [options]

Options:
  --prefix DIR   prefix used at install time (default: \$HOME/.local)
  --purge        also delete history, configuration, logs, and cache socket
  -h, --help     show this help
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
        --purge)
            PURGE=1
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

BIN="$PREFIX/bin/clio"
if [ -x "$BIN" ]; then
    "$BIN" autostart off 2>/dev/null || true
    "$BIN" quit 2>/dev/null || true
fi

# The link may be gone or under another prefix; do not leave clio recording.
APP_BIN="$HOME/Applications/Clio.app/Contents/MacOS/clio"
if [ ! -x "$BIN" ] && [ -x "$APP_BIN" ]; then
    "$APP_BIN" quit 2>/dev/null || true
fi

rm -f "$BIN"
if [ "$(uname -s)" = Darwin ]; then
    rm -rf "$HOME/Applications/Clio.app"
    rm -f "$HOME/Library/LaunchAgents/io.github.a7chax.clio.plist"
fi
rm -f "$PREFIX/share/applications/clio.desktop"
rm -f "$PREFIX/share/icons/hicolor/scalable/apps/clio.svg"
for size in 16 24 32 48 64 128 256 512; do
    rm -f "$PREFIX/share/icons/hicolor/${size}x${size}/apps/clio.png"
done
rm -f "$HOME/.config/systemd/user/clio.service"
rm -f "$HOME/.config/autostart/clio.desktop"

# The GNOME Shell extension. Nothing in this block runs on macOS.
if [ "$(uname -s)" != Darwin ]; then
    EXT_ID="clio@a7chax.github.io"
    if command -v gnome-extensions >/dev/null 2>&1; then
        gnome-extensions disable "$EXT_ID" >/dev/null 2>&1 || true
    fi
    # "disable" fails when GNOME Shell does not know the extension, and when it works it
    # adds the id to the disabled list. Leave the id in neither list.
    if command -v gsettings >/dev/null 2>&1; then
        for key in enabled-extensions disabled-extensions; do
            list="$(gsettings get org.gnome.shell "$key" 2>/dev/null || true)"
            case "$list" in
                *"'$EXT_ID'"*)
                    list="${list//"'$EXT_ID', "/}"
                    list="${list//", '$EXT_ID'"/}"
                    list="${list//"'$EXT_ID'"/}"
                    gsettings set org.gnome.shell "$key" "$list" 2>/dev/null || true
                    ;;
            esac
        done
    fi
    rm -rf "${XDG_DATA_HOME:-$HOME/.local/share}/gnome-shell/extensions/$EXT_ID"
fi

if command -v systemctl >/dev/null 2>&1; then
    systemctl --user daemon-reload 2>/dev/null || true
fi

if [ "$PURGE" = 1 ]; then
    rm -rf "$HOME/.local/share/clio" "$HOME/.local/state/clio" "$HOME/.config/clio"
    echo "Removed clio and its history, configuration, and logs."
else
    echo "Removed clio. History and configuration were kept."
    echo "Run with --purge to delete them."
fi
