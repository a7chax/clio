#!/usr/bin/env bash
# Tests the extension's socket code against a throwaway clio daemon, without GNOME Shell.
#
# The daemon gets its own directories and its own D-Bus session, and no display. So it cannot
# reach the real history, the real settings, the real tray or the clipboard.
set -euo pipefail

cd "$(dirname "$0")/../.."
cargo build --release
bin="$PWD/target/release/clio"

root="$(mktemp -d "${TMPDIR:-/tmp}/clio-ext-test.XXXXXX")"
mkdir -p "$root"/{run,config,data,state,cache,home}
chmod 700 "$root/run"

cleanup() {
    # The test stops the daemons it starts. This catches one that it left behind by crashing.
    if [ -f "$root/pids" ]; then
        while read -r pid; do
            if [ "$(readlink "/proc/$pid/exe" 2>/dev/null)" = "$bin" ]; then
                kill "$pid" 2>/dev/null || true
            fi
        done < "$root/pids"
    fi
    rm -rf "$root"
}
trap cleanup EXIT

env -u DISPLAY -u WAYLAND_DISPLAY -u DBUS_SESSION_BUS_ADDRESS -u XAUTHORITY -u FLATPAK_ID \
    HOME="$root/home" \
    XDG_RUNTIME_DIR="$root/run" \
    XDG_CONFIG_HOME="$root/config" \
    XDG_DATA_HOME="$root/data" \
    XDG_STATE_HOME="$root/state" \
    XDG_CACHE_HOME="$root/cache" \
    GIO_USE_VFS=local \
    dbus-run-session -- \
    gjs -m gnome-extension/tests/client-test.js "$root/run/clio/sock" "$bin" "$root/pids"
