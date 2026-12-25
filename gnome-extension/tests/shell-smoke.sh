#!/usr/bin/env bash
# Loads the extension in a throwaway GNOME Shell and drives its menu there with a virtual keyboard
# and pointer (see shell-driver.js). Prints each check and then PASS or FAIL.
#
#   gnome-extension/tests/shell-smoke.sh [--keep] [--no-appindicator]
#
#   --keep             keep the temp directory, with the screenshots and logs, and print its path
#   --no-appindicator  do not load Ubuntu's AppIndicator extension next to clio's
#
# The Shell is headless and cannot reach the session this is started from:
#   - a clean environment, with HOME and every XDG directory in one temp directory;
#   - its own D-Bus session, and a second private bus in place of the system bus. With the real
#     system bus a second Shell registers itself with GDM and logind as the session of the person
#     logged in. Neither bus starts services, so nothing else runs;
#   - settings in a keyfile in the temp directory, not in dconf;
#   - both extensions installed as system extensions in the temp directory, and installing turned
#     off, so the Shell has no extension it would ask extensions.gnome.org about;
#   - no Xwayland, and a clio with no display, so nothing can read or write a clipboard.
# A copy therefore always fails here. What reaches the clipboard has to be checked by hand.
set -euo pipefail

uuid=clio@a7chax.github.io
driver=clio-smoke-driver@test
appindicator_uuid=ubuntu-appindicators@ubuntu.com
# The Shell is stopped after this many seconds, whatever happens to this script. A run takes
# about 65 seconds.
timeout="${CLIO_SMOKE_TIMEOUT:-180}"
# How long a clio that has just started waits for an extension to attach before it shows a tray
# icon of its own (ATTACH_GRACE in src/daemon.rs).
grace_ms=500

if [ "${1:-}" != --inside ]; then
    # --- Outside: build, make the temp directory, and step into the private environment. ---
    keep=0
    appindicator=1
    for arg in "$@"; do
        case "$arg" in
            --keep) keep=1 ;;
            --no-appindicator) appindicator=0 ;;
            *) sed -n '2,8p' "$0" >&2; exit 2 ;;
        esac
    done
    # prlimit is not optional: without it a Shell that crashes leaves a crash report in /var/crash.
    for tool in gnome-shell gjs dbus-run-session dbus-daemon gdbus prlimit; do
        command -v "$tool" >/dev/null || { echo "shell-smoke: $tool is not installed; nothing was started" >&2; exit 2; }
    done
    [ -d "/usr/share/gnome-shell/extensions/$appindicator_uuid" ] || appindicator=0

    self="$(cd "$(dirname "$0")" && pwd)/$(basename "$0")"
    cd "$(dirname "$0")/../.."
    cargo build --release --bin clio --example shell_smoke_seed

    root="$(mktemp -d "${TMPDIR:-/tmp}/clio-smoke.XXXXXX")"
    # The path goes into XML, JSON and a keyfile as it is, and socket paths end at 107 bytes.
    case "$root" in
        *[!A-Za-z0-9/._-]*) echo "shell-smoke: unusable temp path $root" >&2; rmdir "$root"; exit 2 ;;
    esac
    if [ "${#root}" -gt 80 ]; then
        echo "shell-smoke: $root is too long for a socket path; set TMPDIR to a shorter one" >&2
        rmdir "$root"
        exit 2
    fi
    mkdir -p "$root"/{run,bus,config,data,state,cache,home,out,sysdata/gnome-shell/modes}
    chmod 700 "$root/run" "$root/bus"

    cleanup() {
        # Whatever still runs with the temp runtime directory in its environment was started
        # below. Nothing else on the machine has it.
        local pids=() pid
        for pid in /proc/[0-9]*; do
            [ -r "$pid/environ" ] || continue
            # No "grep -q": it stops reading at a match, and the pipeline then counts as failed.
            if { tr '\0' '\n' < "$pid/environ"; } 2>/dev/null | grep -xF "XDG_RUNTIME_DIR=$root/run" >/dev/null; then
                pids+=("${pid#/proc/}")
            fi
        done
        if [ "${#pids[@]}" -gt 0 ]; then
            kill "${pids[@]}" 2>/dev/null || true
            sleep 1
            kill -9 "${pids[@]}" 2>/dev/null || true
        fi
        if [ "$keep" = 1 ]; then
            echo "kept: $root"
        elif grep -qF " $root/" /proc/self/mountinfo; then
            echo "shell-smoke: something is mounted under $root; not removing it" >&2
        else
            rm -rf --one-file-system "$root"
        fi
    }
    trap cleanup EXIT

    # A bus that only passes messages: with no service directories it can start nothing.
    cat > "$root/bus.conf" <<XML
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:dir=$root/bus</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
XML

    # A session mode with an empty top bar and without the agents of a real session (polkit,
    # network, keyring). It takes the look of this distribution's own mode, so that sizes are
    # the ones a user sees.
    theme=""
    if [ -f /usr/share/gnome-shell/modes/ubuntu.json ]; then
        theme="$(grep -E '"(stylesheetName|themeResourceName|iconsResourceName|colorScheme)"' \
            /usr/share/gnome-shell/modes/ubuntu.json | sed 's/,*[[:space:]]*$/,/')"
    fi
    cat > "$root/sysdata/gnome-shell/modes/clio-smoke.json" <<JSON
{
    "parentMode": "user",
    $theme
    "showWelcomeDialog": false,
    "components": [],
    "enabledExtensions": [],
    "panel": {"left": [], "center": [], "right": []}
}
JSON

    env -i PATH=/usr/local/bin:/usr/bin:/bin LANG=C.UTF-8 \
        USER="$(id -un)" LOGNAME="$(id -un)" \
        HOME="$root/home" \
        XDG_RUNTIME_DIR="$root/run" \
        XDG_CONFIG_HOME="$root/config" \
        XDG_DATA_HOME="$root/data" \
        XDG_STATE_HOME="$root/state" \
        XDG_CACHE_HOME="$root/cache" \
        XDG_DATA_DIRS="$root/sysdata:/usr/local/share:/usr/share" \
        XDG_CURRENT_DESKTOP="${XDG_CURRENT_DESKTOP:-GNOME}" \
        GSETTINGS_BACKEND=keyfile GIO_USE_VFS=local \
        CLIO_SMOKE_ROOT="$root" CLIO_SMOKE_REPO="$PWD" CLIO_SMOKE_TIMEOUT="$timeout" \
        CLIO_SMOKE_APPINDICATOR="$appindicator" \
        dbus-run-session --config-file="$root/bus.conf" -- bash -c '
            export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS"
            exec dbus-run-session --config-file="$CLIO_SMOKE_ROOT/bus.conf" -- bash "$0" --inside
        ' "$self"
    exit $?
fi

# --- Inside the private environment. ---
root="$CLIO_SMOKE_ROOT"
out="$root/out"
bin="$CLIO_SMOKE_REPO/target/release/clio"
src="$CLIO_SMOKE_REPO/gnome-extension"
sock="$XDG_RUNTIME_DIR/clio/sock"
failed=0
ok() { echo "ok   - $*"; }
fail() { echo "FAIL - $*"; failed=1; }
names() {
    gdbus call "--$1" --timeout 5 --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus \
        --method org.freedesktop.DBus.ListNames
}

# Go no further unless all of this is the throwaway environment.
private=1
for var in HOME XDG_RUNTIME_DIR XDG_CONFIG_HOME XDG_DATA_HOME XDG_STATE_HOME XDG_CACHE_HOME; do
    case "${!var}" in "$root"/*) ;; *) echo "$var is not in the temp directory: ${!var}"; private=0 ;; esac
done
for var in DBUS_SESSION_BUS_ADDRESS DBUS_SYSTEM_BUS_ADDRESS; do
    case "${!var:-}" in "unix:path=$root/bus/"*) ;; *) echo "$var is not a private bus: ${!var:-}"; private=0 ;; esac
done
[ "$DBUS_SESSION_BUS_ADDRESS" != "$DBUS_SYSTEM_BUS_ADDRESS" ] || { echo "the two buses are one"; private=0; }
[ -z "${DISPLAY+set}" ] && [ -z "${WAYLAND_DISPLAY+set}" ] || { echo "a display is set"; private=0; }
[ "$GSETTINGS_BACKEND" = keyfile ] || { echo "settings are not in a keyfile"; private=0; }
# A bus that somebody else is on is not ours.
for bus in session system; do
    case "$(names "$bus")" in
        *org.gnome.*|*org.freedesktop.login1*|*org.kde.*) echo "the $bus bus is in use: $(names "$bus")"; private=0 ;;
        *org.freedesktop.DBus*) ;;
        *) echo "the $bus bus does not answer"; private=0 ;;
    esac
done
if [ "$private" != 1 ]; then
    echo "shell-smoke: this is not the private environment; nothing was started" >&2
    exit 2
fi
echo "session bus: $DBUS_SESSION_BUS_ADDRESS"
echo "system bus:  $DBUS_SYSTEM_BUS_ADDRESS"

# The history, written by the store's own code before clio starts.
"$CLIO_SMOKE_REPO/target/release/examples/shell_smoke_seed" "$root" > "$out/seed.json"

shell_pid=""
watchdog=""
daemon_pid=""
stop_shell() {
    if [ -n "$shell_pid" ] && kill "$shell_pid" 2>/dev/null; then
        for _ in $(seq 50); do kill -0 "$shell_pid" 2>/dev/null || break; sleep 0.1; done
        kill -9 "$shell_pid" 2>/dev/null || true
    fi
}
# The clio started here, and the one the driver starts after it has killed the first.
stop_clio() {
    local pid
    for pid in $daemon_pid $(cat "$out/pids" 2>/dev/null); do
        if [ "$(readlink "/proc/$pid/exe" 2>/dev/null)" = "$bin" ]; then
            kill "$pid" 2>/dev/null || true
        fi
    done
}
stop() {
    stop_shell
    stop_clio
    [ -z "$watchdog" ] || kill "$watchdog" 2>/dev/null || true
}
trap stop EXIT

tray_is() {
    gdbus call --session --timeout 5 --dest "org.kde.StatusNotifierItem-$daemon_pid-1" \
        --object-path /StatusNotifierItem --method org.freedesktop.DBus.Properties.Get \
        org.kde.StatusNotifierItem Status 2>/dev/null | grep -F "'$1'" >/dev/null
}
ms() { echo $(($(date +%s%N) / 1000000)); }

before_clio="$(ms)"
env -u DISPLAY -u WAYLAND_DISPLAY "$bin" daemon > "$out/daemon.log" 2>&1 &
daemon_pid=$!
# The driver kills this clio. The shell should not report that.
disown "$daemon_pid"
for _ in $(seq 50); do [ -S "$sock" ] && break; sleep 0.1; done
[ -S "$sock" ] || { echo "shell-smoke: clio did not start; see $out/daemon.log" >&2; exit 1; }

# This clio starts before the Shell, so no extension attaches to it. It gives one $grace_ms ms
# to do so, and then shows its own tray icon. The Shell is started only after that: one that
# came sooner would attach in time, and this clio would never have a tray icon to hide.
tray_after=""
for _ in $(seq 100); do
    if tray_is Active; then tray_after=$(($(ms) - before_clio)); break; fi
    sleep 0.05
done
if [ -n "$tray_after" ]; then ok "with no extension to attach, clio shows its tray icon"
else fail "clio did not show a tray icon"; fi
if [ "${tray_after:-0}" -ge "$grace_ms" ]; then ok "after it gave an extension $grace_ms ms to attach ($tray_after ms after its start)"
else fail "clio showed its tray icon ${tray_after:-no} ms after its start, and gave an extension no time to attach"; fi

# The extension's files, the driver, and the settings that turn both on. They are installed as
# the .deb installs them, for the whole system, which here is a directory in XDG_DATA_DIRS. For
# an extension in the user's own directory the Shell may ask extensions.gnome.org for updates.
extensions="$root/sysdata/gnome-shell/extensions"
mkdir -p "$extensions/$uuid" "$extensions/$driver" "$XDG_CONFIG_HOME/glib-2.0/settings"
cp -R "$src"/{metadata.json,extension.js,client.js,stylesheet.css,icons} "$extensions/$uuid/"
cp "$src/tests/shell-driver.js" "$extensions/$driver/extension.js"
version="$(gnome-shell --version | sed 's/[^0-9]*\([0-9]*\).*/\1/')"
cat > "$extensions/$driver/metadata.json" <<JSON
{"uuid": "$driver", "name": "clio smoke test driver", "description": "Test only.", "shell-version": ["$version"]}
JSON
# The driver comes first: an extension is turned off and on again whenever one before it is.
enabled="'$driver', '$uuid'"
[ "$CLIO_SMOKE_APPINDICATOR" != 1 ] || enabled="'$appindicator_uuid', $enabled"
keyfile="$XDG_CONFIG_HOME/glib-2.0/settings/keyfile"
# With installing turned off the Shell does not look for updates at all. The keyboard layouts
# are for the driver: one without Latin letters, one with other letters on the keys, and one
# with dead keys. Right Alt is the Compose key.
cat > "$keyfile" <<KEYFILE
[org/gnome/shell]
enabled-extensions=[$enabled]
allow-extension-installation=false

[org/gnome/desktop/input-sources]
sources=[('xkb', 'us'), ('xkb', 'ru'), ('xkb', 'us+dvorak'), ('xkb', 'us+intl')]
xkb-options=['compose:ralt']
KEYFILE

# A Shell that crashes would leave a crash report in /var/crash. With this core limit the kernel
# does not call the crash handler.
CLIO_SMOKE_OUT="$out" CLIO_SMOKE_BIN="$bin" CLIO_SMOKE_SEED="$out/seed.json" \
    CLIO_SMOKE_DAEMON_PID="$daemon_pid" CLIO_SMOKE_SHELL_LOG="$root/shell.log" \
    prlimit --core=1:1 gnome-shell --headless --wayland --no-x11 --virtual-monitor 1280x1024 \
    --mode=clio-smoke > "$root/shell.log" 2>&1 &
shell_pid=$!
# Not the "timeout" command: it dies of the signal its child died of, and that is a crash report
# of its own.
(
    trap 'kill "$nap" 2>/dev/null; exit 0' TERM
    sleep "$CLIO_SMOKE_TIMEOUT" & nap=$!
    wait "$nap"
    stop_shell
    stop_clio
) &
watchdog=$!
echo "GNOME Shell $version, pid $shell_pid; clio pid $daemon_pid"

# Waits up to $1 seconds for the command to succeed, as long as the Shell lives.
wait_for() {
    local seconds="$1" tries
    shift
    for ((tries = seconds * 5; tries > 0; tries--)); do
        if "$@" >/dev/null 2>&1; then return 0; fi
        kill -0 "$shell_pid" 2>/dev/null || return 1
        sleep 0.2
    done
    return 1
}
extensions_call() {
    gdbus call --session --timeout 5 --dest org.gnome.Shell --object-path /org/gnome/Shell \
        --method "org.gnome.Shell.Extensions.$1" "$uuid"
}
# 1 is ACTIVE, 2 INACTIVE, 3 ERROR, 4 OUT_OF_DATE.
state_is() { extensions_call GetExtensionInfo | grep -F "'state': <$1.0>" >/dev/null; }
no_error() {
    extensions_call GetExtensionInfo | grep -F "'error': <''>" >/dev/null &&
        [ "$(extensions_call GetExtensionErrors)" = "(@as [],)" ]
}

# The state and the error that the Shell reports for the extension.
describe() {
    extensions_call GetExtensionInfo 2>&1 | grep -o "'state': <[0-9.]*>\|'error': <[^>]*>\|^Error.*" | tr '\n' ' '
}

# Seen from outside, through the interface that the Extensions app and gnome-extensions use. The
# driver says when the Shell has finished starting.
loaded=1
wait_for 30 test -e "$out/started" || { fail "the Shell did not finish starting"; loaded=0; }
if wait_for 30 state_is 1; then ok "the Shell loaded the extension: its state is ACTIVE"
else fail "the extension is not ACTIVE: $(describe)"; loaded=0; fi
if no_error; then ok "it reports no error"
else fail "it reports an error: $(extensions_call GetExtensionErrors 2>&1)"; loaded=0; fi

# The rest needs an extension that loaded.
if [ "$loaded" = 1 ]; then
    if wait_for 5 tray_is Passive; then ok "clio's own tray icon is hidden while it is on"; else fail "clio's tray icon is not hidden"; fi

    if extensions_call DisableExtension >/dev/null && wait_for 10 state_is 2; then ok "turned off over D-Bus: its state is INACTIVE"
    else fail "it did not turn off: $(describe)"; fi
    if no_error; then ok "it reports no error"; else fail "it reports an error: $(extensions_call GetExtensionErrors 2>&1)"; fi
    if wait_for 5 tray_is Active; then ok "clio's own tray icon is back"; else fail "clio's tray icon did not come back"; fi
    if wait_for 5 grep "^disabled-extensions=.*$uuid" "$keyfile"; then ok "the change was written to the settings in the temp directory"
    else fail "the settings in the temp directory did not change: $(tr '\n' ' ' < "$keyfile")"; fi

    if extensions_call EnableExtension >/dev/null && wait_for 10 state_is 1; then ok "turned on again: its state is ACTIVE"
    else fail "it did not turn on again: $(describe)"; fi
    if wait_for 5 tray_is Passive; then ok "clio's own tray icon is hidden again"; else fail "clio's tray icon is not hidden again"; fi

    # Now the driver opens the menu.
    touch "$out/go"
    wait_for "$CLIO_SMOKE_TIMEOUT" test -e "$out/done" || true
    [ ! -e "$out/log" ] || cat "$out/log"
    if [ -e "$out/done" ]; then ok "the driver ran to its end"; else fail "the driver did not finish"; fi
    if grep '^FAIL' "$out/log" >/dev/null 2>&1; then failed=1; fi
    if kill -0 "$shell_pid" 2>/dev/null; then ok "the Shell is still running"; else fail "the Shell died"; fi
    if state_is 1 && no_error; then ok "the extension is still ACTIVE and reports no error"
    else fail "at the end the extension is not ACTIVE: $(describe)"; fi
fi
stop

# What the Shell logged about the extension. A refused copy is logged once; anything else is a
# failure, and so is a number of refusals that is not the number of copies: fewer means that a
# click or Return on a row sent no copy to clio. Errors of other extensions are only counted, but
# for one: the AppIndicator extension logs "this._itemsBeingAdded is null" for each row of a tray
# menu that it was still loading when the icon was hidden. No other tray icon is on this bus, so
# that is clio showing its tray icon and hiding it at once, which it must not do.
copies="$(cat "$out/copies" 2>/dev/null || echo 0)"
awk -v copies="$copies" -v driver="$driver" -v appindicator="$CLIO_SMOKE_APPINDICATOR" '
    { line = $0; gsub(driver, "", line) }
    # A line that is not indented starts a message. The lines of its stack trace are indented.
    /^[^ \t]/ && !/^Stack trace:/ {
        refusal = line ~ /clio: Error: clipboard thread did not answer$/
        if (refusal) refusals++
    }
    line ~ /clio@a7chax\.github\.io|(^|[ :])clio: |Clio(Row|Indicator|Extension)/ && !refusal {
        print NR ": " $0
        bad++
    }
    /^\(gnome-shell:[0-9]+\): / { others += foreign; foreign = 0 }
    /^\(gnome-shell:[0-9]+\): .*_itemsBeingAdded/ { cut_short++ }
    { gsub(/clio@a7chax\.github\.io/, "", line); if (line ~ /gnome-shell\/extensions\/[^\/]+@/) foreign = 1 }
    END {
        others += foreign
        if (bad) print "FAIL - the Shell logged " bad " lines about the extension (above)"
        else print "ok   - the Shell logged no error of the extension"
        if (refusals != copies) print "FAIL - " refusals + 0 " refused copies were logged for " copies " copies"
        else print "ok   - " refusals + 0 " of the " copies " copies were logged as refused, as clio has no clipboard here"
        if (others) print "     " others " messages in the log are errors of other extensions, not counted"
        if (appindicator != 1) cut_short = 0
        if (cut_short) print "FAIL - " cut_short " of them are of the AppIndicator extension, for a clio tray icon that was hidden while its menu was loading"
        else if (appindicator == 1) print "ok   - the AppIndicator extension logged no tray icon that was hidden while its menu was loading"
        exit bad || refusals != copies || cut_short
    }' "$root/shell.log" || failed=1

if [ "$failed" = 0 ]; then
    echo PASS
else
    echo "--- the end of the Shell's log"
    tail -n 40 "$root/shell.log" | cut -c1-300
    echo "--- the end of clio's log"
    tail -n 10 "$XDG_STATE_HOME/clio/clio.log" 2>/dev/null || true
    echo FAIL
fi
exit "$failed"
