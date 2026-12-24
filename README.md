<p align="center">
  <img src="assets/clio.png" width="96" alt="clio icon">
</p>

<h1 align="center">clio</h1>

<p align="center"><strong>The clipboard, remembered.</strong></p>

The clipboard holds one thing at a time. Copy a link, then a command, then a phone number, and the earlier ones are gone. clio keeps the last ten things you copied in the GNOME tray or the Mac menu bar, so you can bring any of them back with one click.

It handles text and screenshots, stays out of the way, and never sends anything off your machine. There is no account, no cloud, and no separate app window to manage. It sits in the tray like a menu: open it, pick what you need, and get back to work.

<p align="center">
  <img src="assets/macos-menu.png" width="368" alt="The clio menu on macOS: a search box, two copied images, six copied texts, and the menu commands">
  <br><sub>The menu on macOS. The GNOME menu shows the same list without the search box and the pictures.</sub>
</p>

## Why clio

- **Recover what you copied.** The last ten text items and images are always one click away.
- **Keep the important ones.** Pin a snippet, address, or command so cleanup does not remove it.
- **Works with screenshots.** Copying an image stores it as an image, not a broken text entry.
- **Private by default.** No network calls, no telemetry, no sync. Your history is a local SQLite file.
- **Tiny footprint.** On Linux the release binary is about 9 MB and idles around 9 MB of memory. On macOS it is about 5 MB and uses about 9 MB after starting and about 16 MB once the menu has been opened.
- **Easy to stop.** Pause capture before copying a password, or clear history from the same menu.

## Install

### macOS

Requires macOS 11 or later, Rust, and the Xcode command line tools:

```sh
./install.sh
```

This builds `Clio.app`, puts it in `~/Applications`, links the `clio` command into `~/.local/bin`, turns on launch at login, and starts it. Use `--no-autostart` or `--no-start` to skip those steps.

macOS may ask whether clio can read the clipboard. Always allow it, or clio cannot record what you copy. The app is signed only for the Mac that built it and is not notarized, so rebuilding it can make macOS ask again, and a copy sent to another Mac will be blocked at first.

### Ubuntu / Debian package

Build the package on this machine, or download the latest `.deb` from [Releases](https://github.com/a7chax/clio/releases):

```sh
./packaging/build-deb.sh
sudo apt install ./dist/clio_0.1.2_amd64.deb
clio start
clio autostart on
```

The tray icon appears when the `ubuntu-appindicators` GNOME extension is enabled.

### Flatpak bundle (sideload)

Download `clio_0.1.2.flatpak` from the release, install the runtime once, then install the bundle:

```sh
flatpak install --user flathub org.freedesktop.Platform//26.08
flatpak install --user ./clio_0.1.2.flatpak
flatpak run io.github.a7chax.clio
```

The bundle is not from Flathub, so updates are manual. Build it yourself with:

```sh
./packaging/build-flatpak-bundle.sh
```

### Flatpak (local build)

The manifest is in the repository; it is not on Flathub yet. Requires `flatpak-builder`, the `org.freedesktop.Sdk//26.08` runtime, and the Rust SDK extension:

```sh
flatpak-builder --user --install --force-clean build-dir \
  flatpak/io.github.a7chax.clio.json
flatpak run io.github.a7chax.clio
```

Inside the sandbox the tray's **Launch at startup** action is disabled because it cannot write the host autostart directory. Add `flatpak run io.github.a7chax.clio` to your desktop's Startup Applications instead. See [`flatpak/README.md`](flatpak/README.md).

### Linux, for one user (no sudo)

Requires Rust and a C compiler:

```sh
./install.sh
```

This builds the release binary, installs it under `~/.local`, adds the desktop entry and icon, enables login autostart, and starts the daemon. Use `./install.sh --no-autostart --no-start` to skip those steps.

To remove it:

```sh
./uninstall.sh          # keeps history and configuration
./uninstall.sh --purge  # removes history, configuration, and logs too
```

### From source

```sh
cargo install --path .
clio start
```

### Start automatically

Use **Launch at startup** in the tray menu, or:

```sh
clio autostart on
```

For restart-on-crash, use the systemd user unit:

```sh
systemctl --user enable --now clio
```

## Using clio

Open the tray icon. The menu lists ten items: pinned ones first, then the most recent:

- `★` marks a pinned item
- `Image · 2.8 KiB` marks a copied image; on macOS the row is the picture itself
- Clicking an item puts it back on the clipboard
- **Pause capture** stops recording until you resume
- **Clear history** deletes all items
- **Settings** opens the configuration file
- **Quit** stops the resident process

Pinned items count toward the ten.

On macOS the menu opens with a search box. Type to search the whole history, not only the ten items shown. Return copies the top result, the arrow keys choose another one, and Escape closes the menu. Search finds text only, in any case, and matches your words in the order you typed them. On GNOME the tray menu cannot hold a search box; use `clio list --query "<words>"` in a terminal.

Shortcuts on macOS:

| Keys | What they do |
| --- | --- |
| ⇧⌘V | Open or close the menu from any app. **Settings** lets you change it |
| ↑ ↓ | Select an item |
| Return | Copy the selected item, or the top search result |
| ⌥⌫ | Delete the selected item |
| ⌥P | Pin or unpin the selected item |

After ⌥⌫ or ⌥P, select an item again before the next one. ⌥P needs a keyboard layout on which it types a character, as US and most Latin layouts do.

⇧⌘V no longer reaches the app in front, where it often means "paste without formatting". If another clipboard manager uses the same shortcut, change one of them.

## Commands

```text
clio start                   start in the background if needed
clio daemon                  run in the foreground
clio status [--json]         health, item count, capture state
clio list [--query Q]        recent rows with ids
clio copy <id>               put one row back on the clipboard
clio pin <id>                pin a row
clio unpin <id>              unpin a row
clio delete <id>             delete a row and its image blob
clio clear                   delete all history
clio pause                   stop recording
clio resume                  resume recording
clio autostart on|off|status manage login autostart
clio path                    print storage and configuration paths
clio quit                    stop the resident process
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

On macOS there is one more setting, the shortcut that opens the menu. **Settings** adds it to the file if it is missing:

```toml
hotkey = "shift+cmd+v"
```

Combine `cmd`, `shift`, `opt` and `ctrl` with a letter, a digit, `space` or `f1` to `f12`. Letters mean their position on a US keyboard; where that key types another letter, as on Dvorak, the shortcut opens the menu but Escape closes it. `""` turns the shortcut off. A change applies within a few seconds of saving, and the menu shows a warning if the shortcut cannot be used. While the file has an error, the current shortcut stays.

The other settings apply after the daemon restarts. If the file cannot be parsed, clio uses the defaults for every setting, including the 7-day retention, and writes a warning to its log.

## How it works

On Linux:

- GNOME Shell 50.1 on Wayland does not expose the data-control clipboard protocol on this machine, so `wl-clipboard-rs` and `wl-paste --watch` cannot be used.
- Capture uses `arboard` through the XWayland clipboard bridge with a 350 ms poll. Text and PNG images are read and written from one dedicated thread, so the resident process remains the only clipboard writer.
- The tray uses `tray-icon`'s pure-Rust `ksni` backend. GTK is not linked.

On macOS:

- clio checks the clipboard's change counter every 350 ms and reads the contents only when it moves.
- PNG images are stored as copied. TIFF and JPEG images are converted to PNG.
- Copying an image in Safari also copies its address; clio stores the image.
- What is already on the clipboard when clio starts or resumes is not stored.
- Items that an app marks as concealed, transient, or auto-generated are not stored.
- The menu is a native `NSMenu`. There is no window or webview.
- Copying a large picture raises memory for a moment: a 5K screenshot peaks at about 170 MB. `Clio.app`, the login item, and `clio start` set `MallocSpaceEfficient=1`, so that memory goes back to the system instead of staying with the process. Running `clio daemon` yourself does not.

On both, history is SQLite with content hashing, deduplication, pins, age retention, and item/byte caps.

The measured details are in [`docs/designs/clio-implementation-notes.md`](docs/designs/clio-implementation-notes.md).

### Storage

- Database: `~/.local/share/clio/history.db`
- Images: `~/.local/share/clio/blobs/<hash>.png`
- Thumbnails: `~/.local/share/clio/thumbs/<hash>.png` (shown in the menu on macOS only)
- Socket: `$XDG_RUNTIME_DIR/clio/sock`, or `~/.local/state/clio/run/sock` on macOS, which ignores `XDG_*` variables
- Login item on macOS: `~/Library/LaunchAgents/io.github.a7chax.clio.plist`
- Log: `~/.local/state/clio/clio.log`

Back up with a consistent database copy, then copy blobs as a superset:

```sh
sqlite3 ~/.local/share/clio/history.db "VACUUM INTO '/tmp/clio-backup.db'"
cp -a ~/.local/share/clio/blobs /tmp/clio-blobs
```

## Privacy

- History is plaintext. Password managers that clear the clipboard after a few seconds do not protect an item captured inside that window.
- On macOS, clio skips items the source app marks as private. It does not detect secrets, and not every app marks them.
- Pause capture before copying secrets, and clear history to purge.
- Any process running as your same user can read the database and the socket.
- Logs contain hashes and byte counts, not clipboard content.

## Limitations

- No popup window. The GNOME menu has no search, shortcut to open it, or keys to delete and pin; on GNOME Wayland these need a Shell extension.
- Search ignores case for the letters A to Z only, and does not find images. macOS does not pass Command shortcuts such as Cmd+A and Cmd+V to a search box in a menu.
- Image previews appear on macOS only.
- Copying an image file in Finder stores the file's name, not the picture.
- No auto-paste. Selecting an item only puts it on the clipboard.
- One format is stored and replayed per item. Rich text is saved as plain text, and a copy that has only HTML is not recorded.
- On Linux, capture depends on the XWayland clipboard bridge.
- Capture polls every 350 ms, so an item replaced sooner than that can be missed.
- On GNOME, tray behavior depends on the AppIndicator extension and GNOME's StatusNotifier support.

## Development

```sh
cargo test
cargo clippy --all-targets
./packaging/build-deb.sh          # Linux
./packaging/macos/build-app.sh   # macOS, writes dist/Clio.app
```

The tray-only build was verified on GNOME Shell 50.1 with Wayland and XWayland. The storage and configuration tests pass without a desktop session. The macOS clipboard tests need a logged-in Mac session and use private pasteboards, so they do not touch your clipboard.
