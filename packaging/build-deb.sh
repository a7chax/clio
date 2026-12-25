#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

VERSION="$(awk -F'"' '/^version = /{print $2; exit}' Cargo.toml)"
ARCH="$(dpkg --print-architecture)"
PKG="clio"
STAGE="dist/stage"
OUT="dist/${PKG}_${VERSION}_${ARCH}.deb"
EXT_ID="clio@a7chax.github.io"
EXT_FILES="metadata.json extension.js client.js stylesheet.css"

# Checked before the build: a package without the extension would be a broken package.
for f in $EXT_FILES icons; do
    if [ ! -e "gnome-extension/$f" ]; then
        echo "gnome-extension/$f is missing from this checkout" >&2
        exit 1
    fi
done

echo "Building release binary..."
cargo build --release

echo "Staging ${PKG} ${VERSION} (${ARCH})..."
rm -rf "$STAGE" "$OUT"
mkdir -p \
    "$STAGE/DEBIAN" \
    "$STAGE/usr/bin" \
    "$STAGE/usr/share/applications" \
    "$STAGE/usr/share/icons/hicolor/scalable/apps" \
    "$STAGE/usr/lib/systemd/user" \
    "$STAGE/usr/share/doc/$PKG"

install -m755 target/release/clio "$STAGE/usr/bin/clio"
install -m644 packaging/clio.desktop "$STAGE/usr/share/applications/clio.desktop"
install -m644 assets/clio.svg "$STAGE/usr/share/icons/hicolor/scalable/apps/clio.svg"
for size in 16 24 32 48 64 128 256 512; do
    mkdir -p "$STAGE/usr/share/icons/hicolor/${size}x${size}/apps"
    install -m644 "assets/icons/$size.png" \
        "$STAGE/usr/share/icons/hicolor/${size}x${size}/apps/clio.png"
done
install -m644 packaging/clio.service "$STAGE/usr/lib/systemd/user/clio.service"

# The GNOME Shell extension, without its tests.
EXT_STAGE="$STAGE/usr/share/gnome-shell/extensions/$EXT_ID"
for f in $EXT_FILES; do
    install -Dm644 "gnome-extension/$f" "$EXT_STAGE/$f"
done
cp -R gnome-extension/icons "$EXT_STAGE/icons"
# The modes in a checkout follow the builder's umask; a package needs fixed ones.
find "$EXT_STAGE" -type d -exec chmod 755 {} +
find "$EXT_STAGE" -type f -exec chmod 644 {} +

install -m644 README.md LICENSE "$STAGE/usr/share/doc/$PKG/"
install -m644 docs/designs/clio-implementation-notes.md "$STAGE/usr/share/doc/$PKG/"

SIZE="$(du -sk "$STAGE" | awk '{print $1}')"

cat > "$STAGE/DEBIAN/control" <<EOF
Package: $PKG
Version: $VERSION
Section: utils
Priority: optional
Architecture: $ARCH
Installed-Size: $SIZE
Depends: libc6, libgcc-s1, xdg-utils
Recommends: gnome-shell-extension-appindicator
Maintainer: a7chax <a7chax@users.noreply.github.com>
Homepage: https://github.com/a7chax/clio
Description: clipboard history in the GNOME tray
 clio keeps a local, plaintext history of copied text and images and lists
 the ten most recent items in the tray menu. Selecting an item puts it back
 on the clipboard. It has no cloud sync and no telemetry.
 .
 The package includes the clio Shell extension for GNOME Shell 50. With it
 turned on, the menu has a search box for the text history, picture rows
 for images, Alt+BackSpace and Alt+P to delete and pin the selected item,
 and Ctrl+Alt+V to open it from any window. Turn it on after the next login with
 "gnome-extensions enable clio@a7chax.github.io".
 .
 Without the clio extension the menu is the plain list, which requires an
 AppIndicator host such as the ubuntu-appindicators GNOME extension.
 Capture uses the XWayland clipboard bridge on GNOME Wayland sessions
 where data-control is unavailable.
EOF

cat > "$STAGE/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = "configure" ]; then
    cat <<'MSG'
clio is installed.

Start it now:
  clio start

Or enable the systemd user service:
  systemctl --user enable --now clio

To start at login without systemd:
  clio autostart on

On GNOME Shell 50, the clio Shell extension gives the menu a search box,
picture rows, keys to delete and pin, and a shortcut that opens it,
Ctrl+Alt+V. GNOME Shell finds a new extension only at login, so log out and
in, then turn it on:
  gnome-extensions enable clio@a7chax.github.io

Until then, and on other desktops, clio uses the plain tray menu.
MSG
fi
exit 0
EOF
chmod 755 "$STAGE/DEBIAN/postinst"

cat > "$STAGE/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = "remove" ] || [ "$1" = "purge" ]; then
    if command -v systemctl >/dev/null 2>&1; then
        systemctl --user daemon-reload 2>/dev/null || true
    fi
fi
exit 0
EOF
chmod 755 "$STAGE/DEBIAN/postrm"

dpkg-deb --root-owner-group -Zxz --build "$STAGE" "$OUT"
echo
echo "Built: $OUT"
dpkg-deb --info "$OUT"
