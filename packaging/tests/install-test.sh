#!/usr/bin/env bash
# Checks install.sh, uninstall.sh and packaging/build-deb.sh without touching the session.
#
# Usage: packaging/tests/install-test.sh [--keep]
#
# Everything happens in one temp directory (under $TMPDIR, or /tmp), removed at the end
# unless --keep is given. Each case gets there:
#   - a copy of the repository with a dummy clio in place of the built binary,
#   - its own HOME, XDG_* directories and runtime directory,
#   - an empty environment and a PATH that holds only stub commands (cargo, systemctl,
#     gnome-shell, gnome-extensions, gsettings) and links to a fixed list of system tools.
# So the real home, settings, session bus, GNOME Shell and running clio are out of reach.
# The stubs log their arguments, and the cases read that log.
#
# Prints one "ok" or "FAIL" line per check, then the two counts. Exits non-zero on any FAIL.
set -uo pipefail

KEEP=0
[ "${1:-}" = "--keep" ] && KEEP=1

if [ "$(uname -s)" != Linux ]; then
    echo "install-test.sh checks the Linux installer and runs only on Linux." >&2
    exit 2
fi

REPO="$(cd "$(dirname "$0")/../.." && pwd)"
T="$(mktemp -d "${TMPDIR:-/tmp}/clio-install-test.XXXXXX")" || exit 1
ID="clio@a7chax.github.io"
STUBS="$T/stubs"
SYSBIN="$T/sysbin"
PASS=0
FAIL=0

cleanup() {
    if [ "$KEEP" = 1 ]; then
        echo "kept: $T"
    else
        # Some cases make a directory read-only.
        chmod -R u+rwx "$T" 2>/dev/null
        rm -rf "$T"
    fi
}
trap cleanup EXIT

ok() { PASS=$((PASS + 1)); echo "  ok    $1"; }
bad() { FAIL=$((FAIL + 1)); echo "  FAIL  $1"; }
check() { # check "name" command...
    local name="$1"; shift
    if "$@" >/dev/null 2>&1; then ok "$name"; else bad "$name"; fi
}
check_not() {
    local name="$1"; shift
    if "$@" >/dev/null 2>&1; then bad "$name"; else ok "$name"; fi
}
has() { grep -qF -- "$2" "$1"; }          # has FILE TEXT
has_i() { grep -qiF -- "$2" "$1"; }
line_of() { grep -nF -- "$2" "$1" | head -1 | cut -d: -f1; }   # line_of FILE TEXT
before() { # before FILE FIRST SECOND: both are there, FIRST on an earlier line
    local a b
    a="$(line_of "$1" "$2")"; b="$(line_of "$1" "$3")"
    [ -n "$a" ] && [ -n "$b" ] && [ "$a" -lt "$b" ]
}
ms_now() { echo $(( $(date +%s%N) / 1000000 )); }

# True for a path inside the temp directory. The scripts under test only ever get such paths.
inside_tmp() {
    case "$1" in
        *..*) return 1 ;;
        "$T"/?*) return 0 ;;
    esac
    return 1
}

# --- the system tools the scripts may use, and nothing else from the machine ---------------

mkdir -p "$SYSBIN" "$STUBS"
for tool in awk basename bash cat chmod cp cut date dirname dpkg dpkg-deb du env find grep \
    head install ls mkdir rm rmdir sed sh sleep sort tar tr uname wc xz; do
    real="$(type -P "$tool")" && ln -s "$real" "$SYSBIN/$tool"
done

# --- stub commands --------------------------------------------------------------------------

cat > "$STUBS/cargo" <<'EOF'
#!/bin/bash
echo "cargo $*" >> "$STUB_LOG"
exit 0
EOF

cat > "$STUBS/gnome-shell" <<'EOF'
#!/bin/bash
echo "gnome-shell $*" >> "$STUB_LOG"
[ "${1:-}" = "--version" ] && echo "${STUB_SHELL_VERSION:-GNOME Shell 50.1}"
exit 0
EOF

cat > "$STUBS/gnome-extensions" <<'EOF'
#!/bin/bash
# STUB_ENABLE_EXIT=N    "enable" fails with N, as for an extension GNOME Shell has not seen.
# STUB_DISABLE_EXIT=N   "disable" fails with N.
# STUB_DISABLE_LISTS=1  a "disable" that works leaves the id in disabled-extensions only,
#                       as GNOME Shell does.
echo "gnome-extensions $*" >> "$STUB_LOG"
case "${1:-}" in
    enable)
        [ "${STUB_ENABLE_EXIT:-0}" = 0 ] || { echo "Extension “$2” does not exist" >&2; exit "$STUB_ENABLE_EXIT"; }
        ;;
    disable)
        [ "${STUB_DISABLE_EXIT:-0}" = 0 ] || exit "$STUB_DISABLE_EXIT"
        if [ "${STUB_DISABLE_LISTS:-0}" = 1 ]; then
            mkdir -p "$STUB_STATE"
            echo "@as []" > "$STUB_STATE/enabled-extensions"
            echo "['$2']" > "$STUB_STATE/disabled-extensions"
        fi
        ;;
esac
exit 0
EOF

cat > "$STUBS/gsettings" <<'EOF'
#!/bin/bash
# A file per key stands in for the settings store.
# STUB_GSETTINGS_EXIT=N     every call fails with N, as without the org.gnome.shell schema.
# STUB_SET_LOST=1           "set" warns, exits 0 and writes nothing, as real gsettings does
#                           when dconf cannot reach the session bus.
# STUB_SET_ALSO_DISABLES=1  a write to enabled-extensions also puts the id in
#                           disabled-extensions, as if the extension was turned off just then.
echo "gsettings $*" >> "$STUB_LOG"
[ "${STUB_GSETTINGS_EXIT:-0}" = 0 ] || { echo "No such schema" >&2; exit "$STUB_GSETTINGS_EXIT"; }
case "$1" in
    get) if [ -f "$STUB_STATE/$3" ]; then cat "$STUB_STATE/$3"; else echo "@as []"; fi ;;
    set)
        if [ "${STUB_SET_LOST:-0}" = 1 ]; then
            echo "(process:1): dconf-WARNING **: failed to commit changes to dconf: Could not connect: No such file or directory" >&2
            exit 0
        fi
        mkdir -p "$STUB_STATE"
        printf '%s\n' "$4" > "$STUB_STATE/$3"
        if [ "${STUB_SET_ALSO_DISABLES:-0}" = 1 ] && [ "$3" = enabled-extensions ]; then
            echo "['clio@a7chax.github.io']" > "$STUB_STATE/disabled-extensions"
        fi
        ;;
esac
exit 0
EOF

cat > "$STUBS/systemctl" <<'EOF'
#!/bin/bash
# Stands in for systemd's user manager. STUB_UNIT_ACTIVE=1 plays a clio.service that is running.
line="systemctl $*"
case " $* " in
    *" is-active "*)
        echo "$line" >> "$STUB_LOG"
        [ "${STUB_UNIT_ACTIVE:-0}" = 1 ] && exit 0
        case " $* " in *" --quiet "*) ;; *) echo inactive ;; esac
        exit 3
        ;;
    *" restart "*)
        # What a restart would run: the unit file as it is now, and whether its binary is there.
        unit="$HOME/.config/systemd/user/clio.service"
        exec_start="$(sed -n 's/^ExecStart=//p' "$unit" 2>/dev/null)"
        bin="${exec_start% daemon}"
        state=missing; [ -x "$bin" ] && state=installed
        echo "$line [ExecStart=$exec_start] [binary $state]" >> "$STUB_LOG"
        exit "${STUB_RESTART_EXIT:-0}"
        ;;
esac
echo "$line" >> "$STUB_LOG"
exit 0
EOF
chmod +x "$STUBS"/*

# stub_path NAME...: a PATH with only these stubs, for a machine that lacks the others.
stub_path() {
    local dir s
    dir="$T/stubs-$(IFS=-; echo "$*")"
    mkdir -p "$dir"
    for s in "$@"; do cp "$STUBS/$s" "$dir/"; done
    echo "$dir:$SYSBIN"
}

# --- a case: its own repository copy, home and log -----------------------------------------

# A temp copy of the repo with a dummy binary. $2 = "noext" leaves gnome-extension/ out.
mkrepo() {
    local dir="$1" ext="${2:-ext}"
    mkdir -p "$dir/docs/designs" "$dir/target/release"
    cp "$REPO/install.sh" "$REPO/uninstall.sh" "$REPO/Cargo.toml" "$REPO/README.md" "$REPO/LICENSE" "$dir/"
    cp -R "$REPO/packaging" "$REPO/assets" "$dir/"
    cp "$REPO/docs/designs/clio-implementation-notes.md" "$dir/docs/designs/"
    if [ "$ext" = ext ]; then
        cp -R "$REPO/gnome-extension" "$dir/gnome-extension"
    fi
    cat > "$dir/target/release/clio" <<'EOF'
#!/bin/bash
# Dummy clio: logs its arguments and plays a daemon with a socket file.
sock="$XDG_RUNTIME_DIR/clio/sock"
state=gone; [ -e "$sock" ] && state=present
echo "clio $* [socket $state]" >> "$STUB_LOG"
case "${1:-}" in
    path) echo "socket: $sock" ;;
    status) [ -e "$sock" ] || { echo "Error: clio is not running" >&2; exit 1; } ;;
    quit)
        [ -e "$sock" ] || { echo "Error: clio is not running" >&2; exit 1; }
        case "${CLIO_QUIT:-prompt}" in
            prompt) rm -f "$sock" ;;
            slow) ( sleep 1; rm -f "$sock" ) >/dev/null 2>&1 & ;;
            stuck) ;;
        esac
        ;;
esac
exit 0
EOF
    chmod +x "$dir/target/release/clio"
}

# fresh CASE [noext]: start a case from nothing. Sets the paths the checks use.
EXTRA=()
RUNPATH="$STUBS:$SYSBIN"
fresh() {
    C="$T/run/$1"
    H="$C/home"
    LOG="$C/stub.log"
    OUT="$C/out.txt"
    STATE="$C/state"
    SOCK="$C/rt/clio/sock"
    EXT="$H/.local/share/gnome-shell/extensions/$ID"
    if [ -e "$C" ]; then chmod -R u+rwx "$C"; rm -rf "$C"; fi
    mkdir -p "$H" "$C/rt/clio" "$STATE"
    mkrepo "$C/repo" "${2:-ext}"
    : > "$LOG"
    EXTRA=()
    RUNPATH="$STUBS:$SYSBIN"
}

# run SCRIPT ARGS...: run one of the case's scripts. Extra environment comes from EXTRA.
run() {
    local script="$1"; shift
    # Never run the installer against a real home.
    if ! inside_tmp "$H" || ! inside_tmp "$C/repo/$script"; then
        echo "refusing to run $script: HOME ($H) or the script is not inside $T" >&2
        exit 1
    fi
    env -i PATH="$RUNPATH" HOME="$H" \
        XDG_DATA_HOME="$H/.local/share" XDG_CONFIG_HOME="$H/.config" \
        XDG_STATE_HOME="$H/.local/state" XDG_CACHE_HOME="$H/.cache" \
        XDG_RUNTIME_DIR="$C/rt" STUB_LOG="$LOG" STUB_STATE="$STATE" \
        "${EXTRA[@]}" bash "$C/repo/$script" "$@" > "$OUT" 2>&1
    RC=$?
}

# A running clio that systemd does not run: only its socket file matters to the installer.
running_clio() { touch "$SOCK"; }
# Stands for a terminal on the desktop. Nothing here connects to a display.
DESKTOP="DISPLAY=:install-test"

# --- the cases ------------------------------------------------------------------------------

echo "== the test's own guard"
check "a home inside the temp directory is accepted" inside_tmp "$T/run/A/home"
check_not "the real home is refused" inside_tmp "${HOME:-/}"
check_not "the temp directory itself is refused" inside_tmp "$T"
check_not "a path that climbs out is refused" inside_tmp "$T/run/../../home"
check_not "an empty home is refused" inside_tmp ""
H="${HOME:-/}"; C="$T/run/guard"
check_not "run refuses to call the installer with the real home" eval '( run install.sh --help )'

echo "== syntax"
for f in install.sh uninstall.sh packaging/build-deb.sh packaging/tests/install-test.sh; do
    check "bash -n $f" bash -n "$REPO/$f"
done

echo "== A: install, the Shell already knows the extension"
fresh A
run install.sh --prefix "$H/prefix" --no-start --no-autostart
check "exit 0" [ "$RC" = 0 ]
for f in metadata.json extension.js client.js stylesheet.css icons/clio-symbolic.svg; do
    check "installed $f, the same bytes as in the repo" cmp "$EXT/$f" "$C/repo/gnome-extension/$f"
done
check "the repo copy has tests/ to leave out" [ -f "$C/repo/gnome-extension/tests/shell-driver.js" ]
check_not "tests/ not installed" [ -e "$EXT/tests" ]
check "nothing else installed" [ "$(cd "$EXT" && find . -type f | sort | tr '\n' ' ')" = "./client.js ./extension.js ./icons/clio-symbolic.svg ./metadata.json ./stylesheet.css " ]
check "unit file names the installed binary" has "$H/.config/systemd/user/clio.service" "ExecStart=$H/prefix/bin/clio daemon"
check_not "--no-start asks systemd nothing about the unit" has "$LOG" "is-active"
check "binary installed" [ -x "$H/prefix/bin/clio" ]
check "gnome-shell --version asked" has "$LOG" "gnome-shell --version"
check "gnome-extensions enable called" has "$LOG" "gnome-extensions enable $ID"
check_not "gsettings set not needed" has "$LOG" "gsettings set"
check_not "clio never run (--no-start --no-autostart)" has "$LOG" "clio "
check "summary: turned on for the next login" has "$OUT" "extension:  turned on for the next login"
check "summary says to log out" has_i "$OUT" "log out"
check "summary names the plain tray menu" has_i "$OUT" "plain tray menu"

echo "== B: install, the Shell does not know it, empty list"
fresh B
EXTRA=(STUB_ENABLE_EXIT=2)
run install.sh --prefix "$H/prefix" --no-start --no-autostart
check "exit 0" [ "$RC" = 0 ]
check "enable tried first" has "$LOG" "gnome-extensions enable $ID"
check "list written" [ "$(cat "$STATE/enabled-extensions" 2>/dev/null)" = "['$ID']" ]
check "the list was read back after the write" [ "$(sed -n '/gsettings set/,$p' "$LOG" | grep -c 'gsettings get org.gnome.shell enabled-extensions')" -ge 1 ]
check "and so was the disabled list" [ "$(sed -n '/gsettings set/,$p' "$LOG" | grep -c 'gsettings get org.gnome.shell disabled-extensions')" -ge 1 ]
check "summary: turned on for the next login" has "$OUT" "extension:  turned on for the next login"
check "summary says to log out" has_i "$OUT" "log out"

echo "== C: install, the Shell does not know it, other extensions enabled"
fresh C
echo "['ubuntu-appindicators@ubuntu.com', 'ding@rastersoft.com']" > "$STATE/enabled-extensions"
# A similar id in the disabled list is not ours.
echo "['other@example.org', 'not-$ID']" > "$STATE/disabled-extensions"
EXTRA=(STUB_ENABLE_EXIT=2)
run install.sh --prefix "$H/prefix" --no-start --no-autostart
check "exit 0" [ "$RC" = 0 ]
check "id appended, others kept" [ "$(cat "$STATE/enabled-extensions")" = "['ubuntu-appindicators@ubuntu.com', 'ding@rastersoft.com', '$ID']" ]
check "disabled-extensions left alone" [ "$(cat "$STATE/disabled-extensions")" = "['other@example.org', 'not-$ID']" ]
check "summary: turned on for the next login" has "$OUT" "extension:  turned on for the next login"

echo "== D: install twice, no duplicate"
EXTRA=(STUB_ENABLE_EXIT=2)
: > "$LOG"
touch "$EXT/dropped-in-a-later-version.js"
check "a stale file is planted" [ -e "$EXT/dropped-in-a-later-version.js" ]
run install.sh --prefix "$H/prefix" --no-start --no-autostart
check "exit 0" [ "$RC" = 0 ]
check "list unchanged" [ "$(cat "$STATE/enabled-extensions")" = "['ubuntu-appindicators@ubuntu.com', 'ding@rastersoft.com', '$ID']" ]
check_not "no second write" has "$LOG" "gsettings set"
check "the stale file of the older copy is gone" [ ! -e "$EXT/dropped-in-a-later-version.js" ]
check "the current files are there" [ -f "$EXT/extension.js" ]
check "summary: turned on for the next login" has "$OUT" "extension:  turned on for the next login"

echo "== E: install, GNOME Shell 49"
fresh E
EXTRA=(STUB_SHELL_VERSION="GNOME Shell 49.2")
run install.sh --prefix "$H/prefix" --no-start --no-autostart
check "exit 0" [ "$RC" = 0 ]
check "files still copied" [ -f "$EXT/extension.js" ]
check_not "enable not called" has "$LOG" "gnome-extensions enable"
check_not "gsettings not called" has "$LOG" "gsettings"
check "reason names the version" has "$OUT" "extension:  installed, not turned on: it needs GNOME Shell 50 (found: GNOME Shell 49.2)"
check_not "no log-out promise" has_i "$OUT" "log out and"

echo "== E2: install, gnome-extensions but no gnome-shell"
fresh E2
RUNPATH="$(stub_path cargo systemctl gnome-extensions gsettings)"
run install.sh --prefix "$H/prefix" --no-start --no-autostart
check "exit 0" [ "$RC" = 0 ]
check "reason given" has "$OUT" "not turned on: it needs GNOME Shell 50 (found: no GNOME Shell)"
check_not "enable not called" has "$LOG" "gnome-extensions"
check_not "gsettings not called" has "$LOG" "gsettings"

echo "== B2: install, enable fails and gsettings has no such schema"
fresh B2
EXTRA=(STUB_ENABLE_EXIT=2 STUB_GSETTINGS_EXIT=1)
run install.sh --prefix "$H/prefix" --no-start --no-autostart
check "exit 0" [ "$RC" = 0 ]
check "files copied" [ -f "$EXT/extension.js" ]
check "says that it could not be turned on" has "$OUT" "could not be turned on"
check "gives the command to run later" has "$OUT" "after the next login, run: gnome-extensions enable $ID"
check_not "no claim that it is on" has "$OUT" "turned on for the next login"
check_not "gsettings' own error is not shown" has "$OUT" "No such schema"

echo "== S1: install, the settings write is lost (gsettings exits 0, nothing written)"
fresh S1
EXTRA=(STUB_ENABLE_EXIT=2 STUB_SET_LOST=1)
run install.sh --prefix "$H/prefix" --no-start --no-autostart
check "exit 0" [ "$RC" = 0 ]
check "files copied" [ -f "$EXT/extension.js" ]
check "the write was tried" has "$LOG" "gsettings set org.gnome.shell enabled-extensions"
check_not "nothing was written" [ -e "$STATE/enabled-extensions" ]
check_not "no claim that it is on" has "$OUT" "turned on for the next login"
check "says that it could not be turned on" has "$OUT" "extension:  installed, but it could not be turned on"
check "gives the command to run later" has "$OUT" "after the next login, run: gnome-extensions enable $ID"
check_not "the raw dconf warning is not shown" has_i "$OUT" "dconf"
check_not "no log-out promise" has_i "$OUT" "log out and"
check "the install is reported as done" has "$OUT" "clio installed."

echo "== S2: install, the id is in the disabled list when the lists are read back"
fresh S2
EXTRA=(STUB_ENABLE_EXIT=2 STUB_SET_ALSO_DISABLES=1)
run install.sh --prefix "$H/prefix" --no-start --no-autostart
check "exit 0" [ "$RC" = 0 ]
check "the enabled list was written" [ "$(cat "$STATE/enabled-extensions" 2>/dev/null)" = "['$ID']" ]
check_not "no claim that it is on" has "$OUT" "turned on for the next login"
check "says that it could not be turned on" has "$OUT" "could not be turned on"
check_not "no log-out promise" has_i "$OUT" "log out and"

echo "== F: install, no gnome-extensions on PATH"
fresh F
RUNPATH="$(stub_path cargo systemctl)"
run install.sh --prefix "$H/prefix" --no-start --no-autostart
check "exit 0" [ "$RC" = 0 ]
check "files still copied" [ -f "$EXT/metadata.json" ]
check "reason given" has "$OUT" "extension:  installed, not turned on: gnome-extensions was not found"
check_not "nothing but cargo and systemctl ran" grep -qv -e '^cargo ' -e '^systemctl ' "$LOG"

echo "== G: install --no-extension, no extension there"
fresh G
run install.sh --prefix "$H/prefix" --no-start --no-autostart --no-extension
check "exit 0" [ "$RC" = 0 ]
check_not "no extension directory" [ -e "$EXT" ]
check_not "no gnome-extensions call" has "$LOG" "gnome-extensions"
check_not "no gsettings call" has "$LOG" "gsettings"
check "binary installed" [ -x "$H/prefix/bin/clio" ]
check "summary: not installed" has "$OUT" "extension:  not installed (--no-extension)"

echo "== G2: install --no-extension over an extension from an earlier install"
fresh G2
EXTRA=(STUB_ENABLE_EXIT=2)
run install.sh --prefix "$H/prefix" --no-start --no-autostart
check "the earlier install put it there" [ -f "$EXT/extension.js" ]
echo "from the earlier install" > "$EXT/extension.js"
: > "$LOG"
EXTRA=()
run install.sh --prefix "$H/prefix" --no-start --no-autostart --no-extension
check "exit 0" [ "$RC" = 0 ]
check "the old files are untouched" [ "$(cat "$EXT/extension.js")" = "from the earlier install" ]
check "the enabled list is untouched" [ "$(cat "$STATE/enabled-extensions")" = "['$ID']" ]
check_not "no gnome-extensions call" has "$LOG" "gnome-extensions"
check_not "no gsettings call" has "$LOG" "gsettings"
check "summary: left as it was" has "$OUT" "extension:  left as it was (--no-extension)"
check_not "summary does not say 'not installed'" has "$OUT" "not installed"
check_not "no log-out promise" has_i "$OUT" "log out and"

echo "== H: install from a checkout without gnome-extension/"
fresh H noext
run install.sh --prefix "$H/prefix" --no-start --no-autostart
check "fails" [ "$RC" != 0 ]
check "says what is missing" has "$OUT" "gnome-extension/"
check "names the way out" has "$OUT" "--no-extension"
check_not "stopped before building" has "$LOG" "cargo"
check_not "nothing installed" [ -e "$H/prefix" ]
run install.sh --prefix "$H/prefix" --no-start --no-autostart --no-extension
check "--no-extension still installs" [ "$RC" = 0 ]

echo "== V1: install, the user turned the extension off (the Shell knows it)"
fresh V1
echo "['other@example.org']" > "$STATE/enabled-extensions"
echo "['off@example.org', '$ID']" > "$STATE/disabled-extensions"
mkdir -p "$EXT"; touch "$EXT/dropped-in-a-later-version.js"
run install.sh --prefix "$H/prefix" --no-start --no-autostart
check "exit 0" [ "$RC" = 0 ]
check "the files are updated" cmp "$EXT/extension.js" "$C/repo/gnome-extension/extension.js"
check "a stale file of the older copy is gone" [ ! -e "$EXT/dropped-in-a-later-version.js" ]
check_not "gnome-extensions enable not called" has "$LOG" "gnome-extensions enable"
check_not "no settings write" has "$LOG" "gsettings set"
check "enabled list unchanged" [ "$(cat "$STATE/enabled-extensions")" = "['other@example.org']" ]
check "disabled list unchanged" [ "$(cat "$STATE/disabled-extensions")" = "['off@example.org', '$ID']" ]
check "summary: installed, left turned off" has "$OUT" "extension:  installed, left turned off"
check "summary gives the enable command" has "$OUT" "gnome-extensions enable $ID"
check_not "no claim that it is on" has "$OUT" "turned on for the next login"
check_not "no log-out promise" has_i "$OUT" "log out and"

echo "== V2: the same, when the Shell does not know it"
fresh V2
echo "['$ID']" > "$STATE/disabled-extensions"
EXTRA=(STUB_ENABLE_EXIT=2)
run install.sh --prefix "$H/prefix" --no-start --no-autostart
check "exit 0" [ "$RC" = 0 ]
check "files copied" [ -f "$EXT/extension.js" ]
check_not "gnome-extensions enable not called" has "$LOG" "gnome-extensions enable"
check_not "no settings write" has "$LOG" "gsettings set"
check_not "the id is not put in the enabled list" [ -e "$STATE/enabled-extensions" ]
check "disabled list unchanged" [ "$(cat "$STATE/disabled-extensions")" = "['$ID']" ]
check "summary: installed, left turned off" has "$OUT" "extension:  installed, left turned off"

echo "== V3: turned off, then uninstall.sh, then install: turned on again"
EXTRA=(STUB_DISABLE_LISTS=1)
run uninstall.sh --prefix "$H/prefix"
check "uninstall exit 0" [ "$RC" = 0 ]
check "uninstall leaves the id in neither list" [ "$(cat "$STATE/enabled-extensions") $(cat "$STATE/disabled-extensions")" = "@as [] []" ]
check_not "extension directory gone" [ -e "$EXT" ]
: > "$LOG"
EXTRA=(STUB_ENABLE_EXIT=2)
run install.sh --prefix "$H/prefix" --no-start --no-autostart
check "install exit 0" [ "$RC" = 0 ]
check "files copied" [ -f "$EXT/extension.js" ]
check "the id is in the enabled list" [ "$(cat "$STATE/enabled-extensions")" = "['$ID']" ]
check "summary: turned on for the next login" has "$OUT" "extension:  turned on for the next login"

echo "== U1: install, the extensions directory cannot be written"
if [ "$(id -u)" = 0 ]; then
    echo "  skipped: root can write anywhere"
else
    fresh U1
    mkdir -p "$(dirname "$EXT")"; chmod 555 "$(dirname "$EXT")"
    running_clio
    EXTRA=("$DESKTOP")
    run install.sh --prefix "$H/prefix"
    check "exit 0" [ "$RC" = 0 ]
    check "summary: not installed, and why" has "$OUT" "extension:  not installed: could not copy it to $EXT"
    check_not "no extension directory" [ -e "$EXT" ]
    check_not "not turned on" has "$LOG" "gnome-extensions enable"
    check_not "no settings read or write" has "$LOG" "gsettings"
    check "autostart still set" has "$LOG" "clio autostart on"
    check "the running clio was still stopped" has "$LOG" "clio quit [socket present]"
    check "and the new one started" has "$LOG" "clio start [socket gone]"
    check "the install is reported as done" has "$OUT" "clio installed."
    check_not "no log-out promise" has_i "$OUT" "log out and"
    check_not "systemctl's answer is not shown" has "$OUT" "inactive"
fi

echo "== U3: install, the old copy cannot be removed"
if [ "$(id -u)" = 0 ]; then
    echo "  skipped: root can remove anything"
else
    fresh U3
    # Only the first step fails here. The copies after it would work.
    mkdir -p "$EXT/old"; touch "$EXT/old/file"; chmod 555 "$EXT/old"
    run install.sh --prefix "$H/prefix" --no-start
    check "exit 0" [ "$RC" = 0 ]
    check_not "nothing is copied over what could not be removed" [ -e "$EXT/extension.js" ]
    check "summary: not installed, and why" has "$OUT" "extension:  not installed: could not copy it to $EXT"
    check_not "not turned on" has "$LOG" "gnome-extensions enable"
    check_not "no settings read or write" has "$LOG" "gsettings"
    check "autostart still set" has "$LOG" "clio autostart on"
    check "the install is reported as done" has "$OUT" "clio installed."
fi

echo "== U2: install, the copy fails half way"
fresh U2
# A directory where a file is expected: the copy of the third file fails.
rm "$C/repo/gnome-extension/client.js"; mkdir "$C/repo/gnome-extension/client.js"
run install.sh --prefix "$H/prefix" --no-start
check "exit 0" [ "$RC" = 0 ]
check_not "the half copied directory is removed" [ -e "$EXT" ]
check "summary: not installed, and why" has "$OUT" "extension:  not installed: could not copy it to $EXT"
check_not "not turned on" has "$LOG" "gnome-extensions enable"
check_not "no settings read or write" has "$LOG" "gsettings"
check "autostart still set" has "$LOG" "clio autostart on"
check "the install is reported as done" has "$OUT" "clio installed."

echo "== I: install restarts a running daemon that systemd does not run"
fresh I
running_clio
EXTRA=("$DESKTOP" CLIO_QUIT=slow)
START=$(ms_now)
run install.sh --prefix "$H/prefix" --no-autostart
MS=$(( $(ms_now) - START ))
check "exit 0" [ "$RC" = 0 ]
check "quit sent while the socket was there" has "$LOG" "clio quit [socket present]"
check "start ran only after the socket was gone" has "$LOG" "clio start [socket gone]"
check "quit came before start" before "$LOG" "clio quit" "clio start"
check "waited about a second ($MS ms)" [ "$MS" -ge 900 ]
check "and no more than 3 s" [ "$MS" -lt 3000 ]
check "systemd was asked whether it runs clio" has "$LOG" "systemctl --user is-active"
check "and asked after daemon-reload" before "$LOG" "daemon-reload" "is-active"
check_not "no systemctl restart for a unit that is not active" has "$LOG" "systemctl --user restart"
check_not "no word about a missing display" has_i "$OUT" "no display"

echo "== J: install, the daemon does not stop"
fresh J
running_clio
EXTRA=("$DESKTOP" CLIO_QUIT=stuck)
START=$(ms_now)
run install.sh --prefix "$H/prefix" --no-autostart
MS=$(( $(ms_now) - START ))
check "exit 0" [ "$RC" = 0 ]
check "gave up after about 3 s ($MS ms)" [ "$MS" -ge 2800 ]
check "and not much later" [ "$MS" -lt 4500 ]
check "start still ran" has "$LOG" "clio start [socket present]"
check "warned that the old daemon is still running" has_i "$OUT" "still running"

echo "== K: install, no daemon running"
fresh K
rm -f "$SOCK"
EXTRA=("$DESKTOP")
START=$(ms_now)
run install.sh --prefix "$H/prefix" --no-autostart
MS=$(( $(ms_now) - START ))
check "exit 0" [ "$RC" = 0 ]
check "no wait when nothing was running ($MS ms)" [ "$MS" -lt 900 ]
check "start ran" has "$LOG" "clio start [socket gone]"
check_not "no systemctl restart" has "$LOG" "systemctl --user restart"

echo "== T1: install from a shell with no display, a clio is running"
for disp in "" "DISPLAY=" "WAYLAND_DISPLAY=wayland-0"; do
    fresh T1
    running_clio
    [ -z "$disp" ] || EXTRA=("$disp")
    run install.sh --prefix "$H/prefix" --no-autostart
    echo "   with: ${disp:-DISPLAY unset}"
    check "exit 0" [ "$RC" = 0 ]
    check "the new binary is installed" [ -x "$H/prefix/bin/clio" ]
    check_not "quit not sent" has "$LOG" "clio quit"
    check_not "start not run" has "$LOG" "clio start"
    check "the running clio's socket was left alone" [ -e "$SOCK" ]
    check "says a clio is running in a desktop session" has_i "$OUT" "a clio is running in a desktop session"
    check "says this shell has no display" has_i "$OUT" "this shell has no display"
    check "says the old build was left running" has_i "$OUT" "old build was left running"
    check "says where to run the commands" has_i "$OUT" "terminal on the desktop"
    check "gives the quit command" has "$OUT" "$H/prefix/bin/clio quit"
    check "gives the start command" has "$OUT" "$H/prefix/bin/clio start"
    check "the install is reported as done" has "$OUT" "clio installed."
done

echo "== T2: install from a shell with no display, no clio running"
fresh T2
rm -f "$SOCK"
run install.sh --prefix "$H/prefix" --no-autostart
check "exit 0" [ "$RC" = 0 ]
check "start ran, as before" has "$LOG" "clio start [socket gone]"
check_not "no word about a missing display" has_i "$OUT" "no display"

echo "== R1: install, the systemd user unit runs clio (no display in this shell)"
fresh R1
running_clio
mkdir -p "$H/.config/systemd/user"
echo "ExecStart=/old/place/clio daemon" > "$H/.config/systemd/user/clio.service"
EXTRA=(STUB_UNIT_ACTIVE=1)
run install.sh --prefix "$H/prefix" --no-autostart
check "exit 0" [ "$RC" = 0 ]
check "restarted through systemd" has "$LOG" "systemctl --user restart clio"
check "exactly once" [ "$(grep -c 'systemctl --user restart' "$LOG")" = 1 ]
check "the unit file already named the new binary, and the binary was there" has "$LOG" "systemctl --user restart clio [ExecStart=$H/prefix/bin/clio daemon] [binary installed]"
check "daemon-reload came before the restart" before "$LOG" "daemon-reload" "systemctl --user restart"
check_not "clio quit not sent" has "$LOG" "clio quit"
check_not "clio start not run" has "$LOG" "clio start"
check_not "the dummy clio was not run at all" grep -q "^clio " "$LOG"
check "the summary is printed" has "$OUT" "clio installed."
check_not "no warning" has_i "$OUT" "could not"
check_not "no word about a missing display" has_i "$OUT" "no display"

echo "== R2: the unit runs clio, with autostart: autostart still set, restart through systemd"
fresh R2
EXTRA=(STUB_UNIT_ACTIVE=1)
run install.sh --prefix "$H/prefix"
check "exit 0" [ "$RC" = 0 ]
check "autostart on" has "$LOG" "clio autostart on"
check "restarted through systemd" has "$LOG" "systemctl --user restart clio"
check_not "clio quit not sent" has "$LOG" "clio quit"
check_not "clio start not run" has "$LOG" "clio start"

echo "== R3: the unit runs clio, --no-start"
fresh R3
running_clio
EXTRA=(STUB_UNIT_ACTIVE=1)
run install.sh --prefix "$H/prefix" --no-autostart --no-start
check "exit 0" [ "$RC" = 0 ]
check_not "no restart" has "$LOG" "restart"
check_not "systemd not asked about the unit" has "$LOG" "is-active"
check_not "clio never run" grep -q "^clio " "$LOG"
check "the running clio's socket was left alone" [ -e "$SOCK" ]

echo "== R4: the unit runs clio, and systemd fails to restart it"
fresh R4
EXTRA=(STUB_UNIT_ACTIVE=1 STUB_RESTART_EXIT=1)
run install.sh --prefix "$H/prefix" --no-autostart
check "restart tried" has "$LOG" "systemctl --user restart clio"
check "says that systemd could not restart it" has_i "$OUT" "could not restart"
check "names the command to look with" has "$OUT" "systemctl --user status clio"
check_not "does not start a second clio outside systemd" has "$LOG" "clio start"
check "the install itself is reported as done" has "$OUT" "clio installed."
check "exit 0" [ "$RC" = 0 ]

echo "== R5: no systemctl on PATH: quit, wait, start"
fresh R5
RUNPATH="$(stub_path cargo gnome-extensions gsettings gnome-shell)"
running_clio
EXTRA=("$DESKTOP" STUB_UNIT_ACTIVE=1)
run install.sh --prefix "$H/prefix" --no-autostart
check "exit 0" [ "$RC" = 0 ]
check_not "systemctl never ran" has "$LOG" "systemctl"
check "quit sent while the socket was there" has "$LOG" "clio quit [socket present]"
check "start ran after the socket was gone" has "$LOG" "clio start [socket gone]"

echo "== L: uninstall"
fresh L
EXTRA=(STUB_ENABLE_EXIT=2)
echo "['a@b', 'c@d']" > "$STATE/enabled-extensions"
run install.sh --prefix "$H/prefix" --no-start --no-autostart
check "installed" [ -f "$EXT/extension.js" ]
: > "$LOG"
EXTRA=()
run uninstall.sh --prefix "$H/prefix"
check "exit 0" [ "$RC" = 0 ]
check "gnome-extensions disable called" has "$LOG" "gnome-extensions disable $ID"
check "id removed, others kept" [ "$(cat "$STATE/enabled-extensions")" = "['a@b', 'c@d']" ]
check_not "extension directory gone" [ -e "$EXT" ]
check "other extensions' parent directory kept" [ -d "$H/.local/share/gnome-shell/extensions" ]
check_not "binary gone" [ -e "$H/prefix/bin/clio" ]

echo "== M: uninstall, id in every position"
for seed in "['$ID']|[]" "['$ID', 'x@y']|['x@y']" "['x@y', '$ID', 'z@w']|['x@y', 'z@w']" "['x@y', '$ID']|['x@y']"; do
    fresh M
    echo "${seed%%|*}" > "$STATE/enabled-extensions"
    echo "${seed%%|*}" > "$STATE/disabled-extensions"
    EXTRA=(STUB_DISABLE_EXIT=1)
    run uninstall.sh --prefix "$H/prefix"
    check "exit 0 with a failing disable" [ "$RC" = 0 ]
    check "enabled ${seed%%|*} -> ${seed##*|}" [ "$(cat "$STATE/enabled-extensions")" = "${seed##*|}" ]
    check "disabled ${seed%%|*} -> ${seed##*|}" [ "$(cat "$STATE/disabled-extensions")" = "${seed##*|}" ]
done

echo "== N: uninstall, nothing to remove, and no GNOME tools"
fresh N
run uninstall.sh --prefix "$H/prefix"
check "exit 0" [ "$RC" = 0 ]
check_not "no write when the id is absent" has "$LOG" "gsettings set"
fresh N
EXTRA=(STUB_GSETTINGS_EXIT=1)
run uninstall.sh --prefix "$H/prefix"
check "exit 0 when gsettings has no such schema" [ "$RC" = 0 ]
fresh N
RUNPATH="$(stub_path cargo systemctl)"
mkdir -p "$EXT"
run uninstall.sh --prefix "$H/prefix"
check "exit 0 without gnome-extensions and gsettings" [ "$RC" = 0 ]
check_not "directory removed anyway" [ -e "$EXT" ]

echo "== O: the macOS path (uname stubbed to Darwin)"
fresh O
mkdir -p "$T/stubs-darwin"
printf '#!/bin/bash\n[ "${1:-}" = "-s" ] && { echo Darwin; exit 0; }\nexec %q "$@"\n' "$(type -P uname)" > "$T/stubs-darwin/uname"
chmod +x "$T/stubs-darwin/uname"
printf '#!/bin/bash\necho "macos-install $*" >> "$STUB_LOG"\n' > "$C/repo/packaging/macos/install.sh"
chmod +x "$C/repo/packaging/macos/install.sh"
RUNPATH="$T/stubs-darwin:$STUBS:$SYSBIN"
run install.sh --prefix "$H/prefix" --no-start --no-extension
check "exit 0" [ "$RC" = 0 ]
check "macOS installer gets the same three arguments" has "$LOG" "macos-install $H/prefix 1 0"
check "and nothing else ran" [ "$(wc -l < "$LOG")" = 1 ]
check_not "no extension directory" [ -e "$EXT" ]
: > "$LOG"
mkdir -p "$EXT"
run uninstall.sh --prefix "$H/prefix"
check "uninstall exit 0" [ "$RC" = 0 ]
check_not "uninstall calls no GNOME tool" grep -q -e gnome-extensions -e gsettings "$LOG"
check "uninstall leaves the Linux extension path alone" [ -d "$EXT" ]

echo "== P: usage"
fresh P
run install.sh --help
check "install --help exit 0" [ "$RC" = 0 ]
check "lists --no-extension" has "$OUT" "--no-extension"
check "lists the extension directory" has "$OUT" "gnome-shell/extensions/$ID"
check "says what happens from a shell with no display" has_i "$OUT" "no display"
check "says that an extension turned off stays off" has_i "$OUT" "stays off"
check "help ran nothing" [ ! -s "$LOG" ]

echo "== Q: build-deb.sh"
if [ -e "$SYSBIN/dpkg-deb" ]; then
    fresh Q
    run packaging/build-deb.sh
    check "exit 0" [ "$RC" = 0 ]
    DEB="$(ls "$C"/repo/dist/clio_*.deb 2>/dev/null | head -1)"
    check "package built" [ -n "$DEB" ]
    dpkg-deb -c "$DEB" > "$C/contents.txt" 2>/dev/null
    dpkg-deb -f "$DEB" > "$C/control.txt" 2>/dev/null
    dpkg-deb --ctrl-tarfile "$DEB" 2>/dev/null | tar -xO ./postinst > "$C/postinst.txt" 2>/dev/null
    P="./usr/share/gnome-shell/extensions/$ID"
    for f in metadata.json extension.js client.js stylesheet.css icons/clio-symbolic.svg; do
        check "package has $f, root-owned, 0644" grep -qE "^-rw-r--r-- root/root .* $P/$f\$" "$C/contents.txt"
    done
    for f in extension.js client.js; do
        check "packaged $f has the same bytes as in the repo" [ "$(dpkg-deb --fsys-tarfile "$DEB" | tar -xO "$P/$f" | sha256sum)" = "$(sha256sum < "$C/repo/gnome-extension/$f")" ]
    done
    check "directories are 0755" grep -qE "^drwxr-xr-x root/root .* $P/icons/\$" "$C/contents.txt"
    check_not "package has no tests/" grep -q "$P/tests" "$C/contents.txt"
    check "keeps the AppIndicator recommendation" has "$C/control.txt" "Recommends: gnome-shell-extension-appindicator"
    check "description names the extension" has_i "$C/control.txt" "Shell extension"
    check "postinst gives the enable command" has "$C/postinst.txt" "gnome-extensions enable $ID"
    check "postinst says after the next login" has_i "$C/postinst.txt" "log"
    check "postinst is valid sh" sh -n "$C/postinst.txt"
    fresh Q noext
    run packaging/build-deb.sh
    check "fails without gnome-extension/" [ "$RC" != 0 ]
    check "says what is missing" has "$OUT" "gnome-extension/"
    check_not "stopped before building" has "$LOG" "cargo"
else
    echo "  skipped: no dpkg-deb"
fi

echo
echo "ok $PASS, FAIL $FAIL"
[ "$FAIL" = 0 ]
