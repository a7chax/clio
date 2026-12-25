#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

PREFIX="${PREFIX:-$HOME/.local}"
DO_AUTOSTART=1
DO_START=1
DO_EXTENSION=1

usage() {
    cat <<EOF
Install clio for the current user (no sudo).

Usage: ./install.sh [options]

Options:
  --prefix DIR      install under DIR (default: \$HOME/.local)
  --no-autostart    do not enable login autostart
  --no-start        do not start the daemon after installing
  --no-extension    do not install the GNOME Shell extension (Linux only)
  -h, --help        show this help

Files installed on macOS:
  ~/Applications/Clio.app
  PREFIX/bin/clio (link into Clio.app)

Files installed on Linux:
  PREFIX/bin/clio
  PREFIX/share/applications/clio.desktop
  PREFIX/share/icons/hicolor/{scalable,16x16..512x512}/apps/clio.*
  ~/.config/systemd/user/clio.service
  ~/.local/share/gnome-shell/extensions/clio@a7chax.github.io/

On Linux, a clio that is already running is stopped and started again, so
the new build runs. One that the systemd user service runs is restarted
with systemctl. Any other running clio is left alone when this shell has
no display, as in an ssh login: the installer then prints the two commands
to run on the desktop. --no-start leaves it alone.

The extension gives the menu a search box, picture rows, keys to delete and
pin, and a shortcut that opens it, Ctrl+Alt+V, on GNOME Shell 50. GNOME Shell
loads it at the next login. Until then, and without it, the plain tray menu is
used. An extension that you
turned off with "gnome-extensions disable" is updated and stays off.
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
        --no-extension)
            DO_EXTENSION=0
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

EXT_ID="clio@a7chax.github.io"
EXT_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/gnome-shell/extensions/$EXT_ID"
EXT_FILES="metadata.json extension.js client.js stylesheet.css"

# Checked before the build, so a checkout without the extension does not end half installed.
if [ "$DO_EXTENSION" = 1 ]; then
    for f in $EXT_FILES icons; do
        if [ ! -e "gnome-extension/$f" ]; then
            echo "gnome-extension/$f is missing from this checkout." >&2
            echo "Use --no-extension to install clio without the GNOME Shell extension." >&2
            exit 1
        fi
    done
fi

# Says whether one of GNOME Shell's lists holds the extension. No when the list cannot be read.
ext_listed() {
    local list
    list="$(gsettings get org.gnome.shell "$1" 2>/dev/null)" || return 1
    case "$list" in
        *"'$EXT_ID'"*) return 0 ;;
    esac
    return 1
}

# Adds the extension to one of GNOME Shell's lists, unless it is already there.
# gsettings prints a dconf warning when the write is lost. The caller reports that case.
ext_list_add() {
    local list
    list="$(gsettings get org.gnome.shell "$1" 2>/dev/null)" || return 1
    case "$list" in
        *"'$EXT_ID'"*) ;;
        *"'"*|*'"'*) gsettings set org.gnome.shell "$1" "${list%]}, '$EXT_ID']" 2>/dev/null ;;
        *) gsettings set org.gnome.shell "$1" "['$EXT_ID']" 2>/dev/null ;;
    esac
}

# Copies the extension's files. It is called from an "if", where "set -e" is off, so each
# step that can fail returns by itself.
install_extension_files() {
    local f
    # Start clean, so a file that a later version drops does not stay behind.
    rm -rf "$EXT_DIR" || return 1
    for f in $EXT_FILES; do
        install -Dm644 "gnome-extension/$f" "$EXT_DIR/$f" || return 1
    done
    cp -R gnome-extension/icons "$EXT_DIR/icons"
}

# Turns the extension on for the next login. Sets EXT_STATUS for the summary.
enable_extension() {
    local version
    if ! command -v gnome-extensions >/dev/null 2>&1; then
        EXT_STATUS="installed, not turned on: gnome-extensions was not found"
        return
    fi
    version="$(gnome-shell --version 2>/dev/null || true)"
    case "$version" in
        "GNOME Shell 50"|"GNOME Shell 50."*) ;;
        *)
            EXT_STATUS="installed, not turned on: it needs GNOME Shell 50 (found: ${version:-no GNOME Shell})"
            return
            ;;
    esac
    # "gnome-extensions disable" puts the id in the disabled list. An update keeps that
    # choice. uninstall.sh takes the id out again, so an install after it turns the
    # extension on.
    if ext_listed disabled-extensions; then
        EXT_STATUS="installed, left turned off: to turn it on, run: gnome-extensions enable $EXT_ID"
        return
    fi
    EXT_STATUS="turned on for the next login"
    if gnome-extensions enable "$EXT_ID" >/dev/null 2>&1; then
        return
    fi
    # GNOME Shell looks for extensions once, at login, and refuses to enable one it has
    # not seen. Write the list it reads at the next login instead.
    ext_list_add enabled-extensions || true
    # gsettings exits with success even when the write is lost, as it is without a session
    # bus. So read the lists back. The disabled list wins in GNOME Shell.
    if ext_listed enabled-extensions && ! ext_listed disabled-extensions; then
        return
    fi
    EXT_STATUS="installed, but it could not be turned on: after the next login, run: gnome-extensions enable $EXT_ID"
}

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

EXT_STATUS="not installed (--no-extension)"
if [ "$DO_EXTENSION" = 1 ]; then
    echo "Installing $EXT_DIR"
    if install_extension_files; then
        enable_extension
    else
        # clio works without the extension, so the install goes on. Half an extension
        # must not stay for GNOME Shell to load at the next login.
        rm -rf "$EXT_DIR" 2>/dev/null || true
        EXT_STATUS="not installed: could not copy it to $EXT_DIR"
    fi
elif [ -e "$EXT_DIR" ]; then
    # An earlier install put it there. It is neither updated nor removed.
    EXT_STATUS="left as it was (--no-extension)"
fi

if [ "$DO_AUTOSTART" = 1 ]; then
    "$BIN" autostart on
fi

if [ "$DO_START" = 1 ]; then
    # A clio that is already running keeps the old binary, and "start" would leave it.
    if command -v systemctl >/dev/null 2>&1 \
        && systemctl --user is-active --quiet clio 2>/dev/null; then
        # The systemd user unit runs this clio. "quit" ends it with success, after which
        # systemd does not start it again, and "start" would run the new build outside
        # systemd. The unit file written above already names the new binary.
        if ! systemctl --user restart clio; then
            echo "systemd could not restart clio, so it may not be running." >&2
            echo "Look at: systemctl --user status clio" >&2
        fi
    elif [ -z "${DISPLAY:-}" ] && "$BIN" status >/dev/null 2>&1; then
        # Capture goes through X11. A clio started from this shell would have no display
        # and record nothing, so the one that runs on the desktop is not replaced by it.
        echo "A clio is running in a desktop session. This shell has no display, so the" >&2
        echo "old build was left running. In a terminal on the desktop, run:" >&2
        echo "  $BIN quit" >&2
        echo "  $BIN start" >&2
    else
        if "$BIN" quit >/dev/null 2>&1; then
            # The daemon removes its socket as it stops. Wait for that, three seconds at most.
            SOCK="$("$BIN" path 2>/dev/null | sed -n 's/^socket: *//p' || true)"
            [ -n "$SOCK" ] || sleep 1
            tries=30
            while [ -n "$SOCK" ] && [ -e "$SOCK" ] && [ "$tries" -gt 0 ]; do
                sleep 0.1
                tries=$((tries - 1))
            done
            if [ -n "$SOCK" ] && [ -e "$SOCK" ]; then
                echo "The clio that was running did not stop, so the old build is still running." >&2
                echo "Run '$BIN quit' and then '$BIN start'." >&2
            fi
        fi
        "$BIN" start
    fi
fi

cat <<EOF

clio installed.

  binary:     $BIN
  autostart:  $([ "$DO_AUTOSTART" = 1 ] && echo enabled || echo disabled)
  extension:  $EXT_STATUS
  plain tray: visible if the AppIndicator extension is enabled

EOF

if [ "$EXT_STATUS" = "turned on for the next login" ]; then
    cat <<EOF
Log out and log in again to get the menu with the search box: GNOME Shell
loads a new or changed extension only at login. Until it has loaded the
extension, the plain tray menu is used.

EOF
fi

cat <<EOF
If $PREFIX/bin is not in PATH, add it:

  export PATH="$PREFIX/bin:\$PATH"

Or use the systemd user service instead of autostart:

  systemctl --user enable --now clio

Uninstall with: ./uninstall.sh --prefix "$PREFIX"
EOF
