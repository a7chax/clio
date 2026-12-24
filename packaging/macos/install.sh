#!/usr/bin/env bash
# macOS half of ../../install.sh, which parses the options.
# Usage: install.sh PREFIX DO_AUTOSTART DO_START
set -euo pipefail

cd "$(dirname "$0")/../.."
PREFIX="$1" DO_AUTOSTART="$2" DO_START="$3"

APP="$HOME/Applications/Clio.app"
BIN="$PREFIX/bin/clio"

./packaging/macos/build-app.sh

# Stop any running clio, wherever it was started from, or the new one would not start.
if dist/Clio.app/Contents/MacOS/clio quit 2>/dev/null; then
    sleep 1
fi

echo "Installing $APP"
mkdir -p "$HOME/Applications" "$PREFIX/bin"
rm -rf "$APP"
cp -R dist/Clio.app "$APP"
ln -sf "$APP/Contents/MacOS/clio" "$BIN"

[ "$DO_AUTOSTART" = 0 ] || "$BIN" autostart on
[ "$DO_START" = 0 ] || "$BIN" start

cat <<MSG

clio installed.

  app:        $APP
  command:    $BIN
  $("$BIN" autostart status)

macOS may ask whether clio can read the clipboard. Choose to always allow it,
or clio cannot record what you copy. You can change this in System Settings.

If $PREFIX/bin is not in PATH, add it:

  export PATH="$PREFIX/bin:\$PATH"

Uninstall with: ./uninstall.sh --prefix "$PREFIX"
MSG
