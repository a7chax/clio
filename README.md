# clio

Clipboard history that lives in the tray menu. Copy text or an image, then pick it again from the top-bar menu. No application window, no search dialog, no cloud, no telemetry.

Everything stays on the machine. The history database is plaintext; it is not encrypted and it is readable by any process running as the same user.

## What it does

- Captures text and PNG screenshots/images copied on this GNOME session
- Keeps the ten most recent items in the tray menu, newest first, pinned items marked with `★`
- Clicking a menu item puts it back on the clipboard
- Pin, pause, launch-at-startup, settings, clear history, and quit from the same menu
- SQLite storage with hashing, deduplication, pins, age retention, item and byte caps
- Command-line control for status, listing, copying, pinning, deleting, pausing, and clearing

There is no search field because a native tray menu cannot host one. The list is exactly what the menu shows: the ten most recent items. Images appear as an `Image · size` entry.

## Measured environment

GNOME Shell 50.1 on Wayland does **not** expose `ext-data-control` or `wlr-data-control` on this machine. `wl-clipboard-rs` reports `A required Wayland protocol ... is not supported`, and `wl-paste --watch` refuses the same way. One-shot `wl-paste` still works through the older data-device path.

Capture therefore uses `arboard` through XWayland with a 350 ms poll. Text and PNG images copied in the session are visible through the bridge; the recorded evidence is in `docs/designs/clio-implementation-notes.md`. If GNOME gains data-control, the capture backend can move back to an event-driven path.

## Build

Requirements:

- Rust 1.90 or newer (tested with 1.96)
- A C compiler for bundled SQLite
- An XWayland display (`DISPLAY` is set in this GNOME session)
- `libxkbcommon`, `fontconfig`, and the usual X11 runtime libraries; no GTK needed

```sh
cargo build --release
cargo test
```

Run the tests without a desktop session:

```sh
cargo test --lib
```

## Start

```sh
./target/release/clio start
```

`start` launches the resident process in the background if it is not already running. For a foreground process with logs on stderr:

```sh
./target/release/clio daemon
```

The tray icon appears if the `ubuntu-appindicators` GNOME extension is enabled. On this machine it is.

### Autostart

Use **Launch at startup** in the tray menu, or write:

`~/.config/autostart/clio.desktop`

```ini
[Desktop Entry]
Type=Application
Name=clio
Comment=Local clipboard history
Exec="/absolute/path/to/clio" daemon
Terminal=false
X-GNOME-Autostart-enabled=true
```

XDG autostart does not restart a crashed process. For restart-on-crash, use `packaging/clio.service` as a systemd user unit and adjust `ExecStart`.

## Commands

```text
clio start                 start in the background if needed
clio daemon                run in the foreground
clio status [--json]       health, item count, watcher state
clio list [--query Q]      recent rows
clio copy <id>             put one row back on the clipboard
clio pin <id>              pin a row
clio unpin <id>            unpin a row
clio delete <id>           delete a row and its image blob
clio clear                 delete all history
clio pause                 stop recording
clio resume                resume recording
clio path                  print storage and config paths
clio quit                  stop the resident process
```

Use `clio list` to find ids; the tray menu does not display them.

## Configuration

`~/.config/clio/config.toml`:

```toml
max_items = 500
max_text_bytes = 1048576
max_image_bytes = 33554432
max_total_bytes = 268435456
retention_days = 7
```

Changes apply after the daemon restarts. Invalid values fall back to defaults and print a warning. The tray **Settings** item opens this file in the default editor.

## Storage

- Database: `~/.local/share/clio/history.db`
- Image blobs: `~/.local/share/clio/blobs/<hash>.png`
- Thumbnails: `~/.local/share/clio/thumbs/<hash>.png` (generated, not shown in the current menu)
- Socket: `$XDG_RUNTIME_DIR/clio/sock`
- Log: `~/.local/state/clio/clio.log`

Back up with a consistent database copy, then copy blobs as a superset:

```sh
sqlite3 ~/.local/share/clio/history.db "VACUUM INTO '/tmp/clio-backup.db'"
cp -a ~/.local/share/clio/blobs /tmp/clio-blobs
```

## Privacy

- Capture is plaintext. Password managers that clear the clipboard after a few seconds do not protect an item captured inside that window.
- Use **Pause capture** before copying secrets, and **Clear history** to purge.
- Any process running as your user can read the database and the socket.
- Logs contain hashes and byte counts, not clipboard content.

## Limitations

- No search; the native menu shows the ten most recent items.
- No thumbnails in the menu; images are listed by size.
- No global hotkey and no popup window. GNOME Wayland does not allow either without a Shell extension.
- No auto-paste. Selecting an item only puts it on the clipboard.
- One MIME type is stored and replayed per item. HTML-only copies replay as text.
- Capture depends on the XWayland clipboard bridge and polls every 350 ms.
- Tray behavior depends on the AppIndicator extension and GNOME's StatusNotifier support.
