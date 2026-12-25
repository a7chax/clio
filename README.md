<p align="center">
  <img src="assets/clio.png" width="96" alt="clio icon">
</p>

<h1 align="center">clio</h1>

<p align="center"><strong>The clipboard, remembered.</strong></p>

The clipboard holds one thing at a time. Copy a link, then a command, then a phone number, and the earlier ones are gone. clio keeps the last ten things you copied in the GNOME tray or the Mac menu bar, so you can bring any of them back with one click.

It handles text and screenshots, stays out of the way, and never sends anything off your machine. There is no account, no cloud, and no separate app window to manage. It sits in the tray like a menu: open it, pick what you need, and get back to work.

<table align="center">
  <tr>
    <th>macOS</th>
    <th>GNOME 50, with the clio Shell extension</th>
  </tr>
  <tr>
    <td align="center" valign="top">
      <img src="assets/macos-menu.png" width="340" alt="The clio menu on macOS: a search box, two copied images, six copied texts, and the menu commands">
    </td>
    <td align="center" valign="top">
      <img src="assets/gnome-menu.png" width="380" alt="The clio menu on GNOME 50 with the clio Shell extension: a search box, a pinned text marked with a star, two copied images, five copied texts, and the menu commands">
    </td>
  </tr>
</table>

<p align="center"><sub>Both pictures show the running menu with sample items. On GNOME without the extension, the plain tray menu shows the same list without the search box and the pictures.</sub></p>

## Why clio

- **Recover what you copied.** The last ten text items and images are always one click away.
- **Keep the important ones.** Pin a snippet, address, or command so cleanup does not remove it.
- **Works with screenshots.** Copying an image stores it as an image, not a broken text entry.
- **Private by default.** No network calls, no telemetry, no sync. Your history is a local SQLite file.
- **Tiny footprint.** On Linux the release binary is about 9 MB and idles around 9 MB of memory. This was measured before the clio Shell extension existed; the extension runs inside GNOME Shell, so its memory is not part of clio's figure. On macOS it is about 5 MB and uses about 9 MB after starting and about 16 MB once the menu has been opened.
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

A package built from this tree also installs the clio Shell extension for GNOME 50, but a package cannot turn it on for you. The `.deb` of release 0.1.2 was built before the extension existed and does not contain it; releases after 0.1.2 will. See [GNOME Shell extension](#gnome-shell-extension).

### Flatpak bundle (sideload)

Download `clio_0.1.2.flatpak` from the release, install the runtime once, then install the bundle:

```sh
flatpak install --user flathub org.freedesktop.Platform//26.08
flatpak install --user ./clio_0.1.2.flatpak
flatpak run io.github.a7chax.clio
```

The bundle is not from Flathub, so updates are manual. A Flatpak cannot install a Shell extension, so the Flatpak keeps the plain tray menu, without search and pictures. Build it yourself with:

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

This builds the release binary, installs it under `~/.local`, adds the desktop entry, the icon and the systemd user unit file, enables login autostart, and starts the daemon. If clio is already running, the installer stops it and starts it again, so that the new build runs. A clio that the systemd user unit runs is restarted with `systemctl --user restart clio` instead. Any other running clio is left running, on the old build, when the installer's shell has no display (`DISPLAY` is not set), as in an ssh login: a clio started from there could not capture anything. The installer then prints the two commands to run in a terminal on the desktop.

It also copies the clio Shell extension to `~/.local/share/gnome-shell/extensions/clio@a7chax.github.io/`. When `gnome-extensions` is installed and GNOME Shell is version 50, it turns the extension on for the next login. It tries `gnome-extensions enable` first. GNOME Shell refuses that for an extension it has not seen yet, so the installer then writes the id to the list of enabled extensions that GNOME Shell reads at login, and reads the list back to see that the write arrived. The `extension:` line of the summary at the end says what happened:

- **turned on for the next login.** GNOME Shell loads the extension after you log out and in. If GNOME Shell already knew the extension from an earlier install, `gnome-extensions enable` takes effect at once, and the summary still says this.
- **installed, left turned off.** You had turned the extension off with `gnome-extensions disable`. The files are updated and it stays off.
- **installed, not turned on**, or **installed, but it could not be turned on.** `gnome-extensions` is missing, GNOME Shell is not version 50, or the write to GNOME Shell's settings did not arrive, as happens without a session bus. The line gives the reason, or the command to run after the next login.
- **not installed: could not copy it.** The files could not be copied. The installer removes the partial copy and installs the rest of clio.

Until GNOME Shell has loaded the extension, and on other setups, the plain tray menu is used. See [GNOME Shell extension](#gnome-shell-extension).

Options:

| Option | What it does |
| --- | --- |
| `--no-autostart` | Does not enable login autostart |
| `--no-start` | Does not start clio, and leaves a running clio as it is, on the old build |
| `--no-extension` | Does not copy, update, remove or turn on the Shell extension. A copy from an earlier install stays as it is |

To remove it:

```sh
./uninstall.sh          # keeps history and configuration
./uninstall.sh --purge  # removes history, configuration, and logs too
```

`uninstall.sh` also turns the Shell extension off, takes its id out of GNOME Shell's lists of enabled and disabled extensions, and deletes its directory under `~/.local/share/gnome-shell/extensions/`. It does not touch the copy that the `.deb` puts in `/usr/share`.

### GNOME Shell extension

On GNOME Shell 50, the clio Shell extension draws the menu in place of the plain tray menu. It adds what the plain menu cannot hold:

- a search box at the top, which searches the text of the whole history
- image rows shown as pictures
- keys that delete and pin the highlighted row while the menu stays open
- a shortcut, Ctrl+Alt+V, that opens the menu from any window
- a menu that opens at once on a single click

The extension is in [`gnome-extension/`](gnome-extension/) and its id is `clio@a7chax.github.io`. `install.sh` installs it and turns it on for the next login, unless you pass `--no-extension` or had turned it off before. A `.deb` built from this tree installs it in `/usr/share/gnome-shell/extensions/` and cannot turn it on. The `.deb` of release 0.1.2 does not contain it. The Flatpak and `cargo install` do not install it. It does not load on other GNOME versions, because its `metadata.json` lists GNOME Shell 50 only. All of these keep the plain tray menu.

GNOME Shell looks for new extensions only when a session starts, so log out and in after installing. Do the same after updating clio: until then GNOME Shell keeps running the extension code it has already loaded. If you installed a `.deb` that contains the extension, or the menu is still the plain one after that login, run this once:

```sh
gnome-extensions enable clio@a7chax.github.io
```

The search box has the keyboard when the menu opens, and it is empty each time. Keys in the menu:

| Keys | What they do |
| --- | --- |
| Typing | Goes to the search box, also while a row is highlighted. So do dead keys and the Compose key |
| ↑ ↓ | Move between the search box and the rows |
| ← → Home End | Move the caret in the search box. While a row is highlighted, they do so only when a search is typed |
| Return, or Enter on the number pad | On a highlighted row, copy it and close the menu. In the search box, copy the top search result and close the menu; with nothing typed, do nothing |
| Alt+BackSpace or Alt+Delete | Delete the highlighted row |
| Alt+P | Pin or unpin the highlighted row |
| Escape | Close the menu |

After a delete or a pin the menu stays open and the highlight stays at the same place in the list, so a second Alt+BackSpace deletes the row that moved up to that place. A key that is held down acts once. These keys need a highlighted row: while the keyboard is in the search box, Alt+P does nothing.

Alt+P is Alt and the key that types p. On a keyboard layout without Latin letters, such as Russian, it is Alt and the key in the place of P on a US keyboard. This was tried with a Russian layout only.

A row is highlighted when the arrow keys move to it or the pointer moves over it. A pointer that only rests on the list does not take the highlight when the rows are listed again, which happens after each typed character and after a delete or a pin. So while you type, the keyboard stays in the search box, and Return copies the top result, not the row under the pointer.

With nothing typed, ← and → on a highlighted row switch to the menu of the neighbouring top bar icon, as in other GNOME menus.

Ctrl+Alt+V opens the menu from any window, and closes it again. It means Ctrl, Alt and the key that types v, also with Caps Lock on. On a layout without Latin letters, such as Russian, it is the key in the place of V on a US keyboard.

- The shortcut is fixed; there is no setting for it.
- While clio is running, Ctrl+Alt+V no longer reaches the app in front. Some apps use it themselves: in JetBrains IDEs it is "Introduce Variable". When clio is not running, or the extension is off, the app gets it again.
- If another program already holds Ctrl+Alt+V for the whole desktop, clio leaves it alone and writes a line to the GNOME Shell log. The icon still opens the menu.
- It does nothing while the top bar is hidden, as under a fullscreen window, or while the screen is locked.

Below the history the menu has the rows of the plain menu: **Pause capture**, which reads **Resume capture** while capture is paused, **Launch at startup**, **Settings…**, **Clear history** and **Quit**. **Launch at startup** has a check mark at the right end of its row while it is on. A capture problem that clio reports is shown in a `⚠` row under the history. An image row whose thumbnail file is missing or cannot be read shows its `Image · 2.8 KiB` text instead of a picture. For a screen reader, the name of a pinned row begins with "Pinned:", and **Launch at startup** has the checked state while it is on; this was read from inside the test Shell, and no screen reader was run.

The extension shows its icon only while it is connected to a running clio. When clio is not running, the extension shows no icon and no menu; the icon appears when clio starts. If clio stops while the menu is open, the menu closes. **Quit** stops clio, so the icon goes away.

While the extension is connected to clio, clio shows no tray icon of its own, so the top bar has one clio icon. A clio that the extension connects to within half a second of its start makes no tray icon at all while that connection lasts. Otherwise clio makes its tray icon half a second after it starts, and hides it when the extension connects later. When the connection ends, because the extension is turned off or stops loading, clio shows its tray icon again.

That tray icon and its plain menu are drawn by the AppIndicator extension (`ubuntu-appindicators`), not by GNOME Shell itself. On a GNOME without it, there is no clio icon while the clio extension is off or not loading. clio still records, and the `clio` commands still work.

To go back to the plain menu yourself:

```sh
gnome-extensions disable clio@a7chax.github.io
```

The extension is JavaScript that runs inside GNOME Shell. It only draws the menu and asks clio for the rows; clio still does all the clipboard and history work.

What has been checked so far:

- A test script opened and operated the menu in a throwaway headless GNOME Shell 50.1 (see [Development](#development)). This covers search, the keys, the pointer and the rows below the history. The clio in that test has no clipboard and refuses every copy.
- In a logged-in session (GNOME Shell 50.1 on Ubuntu 26.04, Wayland, 25 December 2026): the extension loaded at login and showed the only clio icon, the menu opened with the search box focused, a pinned row and picture rows, and a click on a text row put that text on the clipboard. The GNOME picture at the top of this page is from that session. The clicks were sent by a script, with sample items in the history.
- Ctrl+Alt+V has been checked only in the headless test Shell. That includes one run by hand with a GTK window in front: the window did not get the keys while clio was running, and got them after clio quit.
- Nothing else has been checked in a logged-in session yet. That includes Ctrl+Alt+V, typing a search, Return, the arrow keys, Alt+BackSpace, Alt+P, copying a picture row, the rows below the history, the lock screen, and turning the extension off.

### From source

```sh
cargo install --path .
clio start
```

This installs the binary only, without the clio Shell extension.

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
- `Image · 2.8 KiB` marks a copied image; on macOS, and on GNOME 50 with the clio Shell extension, the row is the picture itself
- Clicking an item puts it back on the clipboard
- **Pause capture** stops recording until you resume
- **Clear history** deletes all items
- **Settings** opens the configuration file
- **Quit** stops the resident process

Pinned items count toward the ten.

On macOS, and on GNOME 50 with the clio Shell extension, the menu opens with a search box. Type to search the whole history, not only the ten items shown. Return copies the top result, the arrow keys choose another one, and Escape closes the menu. Search finds text only, in any case, and matches your words in the order you typed them. The plain GNOME tray menu cannot hold a search box. It is what you get from the Flatpak, on other GNOME versions, and while the extension is off; there, use `clio list --query "<words>"` in a terminal.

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

On GNOME 50 with the clio Shell extension, Ctrl+Alt+V opens or closes the menu, Alt+BackSpace or Alt+Delete deletes the highlighted item and Alt+P pins or unpins it. The full list is under [GNOME Shell extension](#gnome-shell-extension). Without the extension, Linux has no shortcut that opens the menu.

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
- On GNOME Shell 50 with the clio Shell extension turned on, the extension draws the menu. It asks the resident process for the rows over the socket and sends back what you choose. It does not read the clipboard or open the database. It also holds the Ctrl+Alt+V shortcut while it is connected. The resident process waits half a second after it starts before it makes its own tray icon. If the extension has connected by then, it makes none; if the extension connects later, it hides the icon. It makes or shows the icon when the connection ends.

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
- Thumbnails: `~/.local/share/clio/thumbs/<hash>.png` (shown in the menu on macOS, and on GNOME 50 with the clio Shell extension)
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

- No popup window. On Linux, the shortcut that opens the menu needs the clio Shell extension on GNOME 50, and it cannot be changed.
- On GNOME, search, picture rows, and the keys to delete and pin need the clio Shell extension on GNOME 50. The Flatpak, other GNOME versions, and setups without the extension keep the plain list.
- The clio Shell extension lists GNOME Shell 50 only and needs a log-out and log-in after it is installed. On another GNOME version it does not load, and the plain tray menu is used.
- Search ignores case for the letters A to Z only, and does not find images. macOS does not pass Command shortcuts such as Cmd+A and Cmd+V to a search box in a menu.
- Image previews appear on macOS, and on GNOME 50 with the clio Shell extension.
- Copying an image file in Finder stores the file's name, not the picture.
- No auto-paste. Selecting an item only puts it on the clipboard.
- One format is stored and replayed per item. Rich text is saved as plain text, and a copy that has only HTML is not recorded.
- On Linux, capture depends on the XWayland clipboard bridge.
- Capture polls every 350 ms, so an item replaced sooner than that can be missed.
- On GNOME, the plain tray menu depends on the AppIndicator extension and GNOME's StatusNotifier support. Without it, clio has an icon only while the clio Shell extension is on and loaded.

## Development

```sh
cargo test
cargo clippy --all-targets
gnome-extension/tests/run.sh          # Linux, the extension's socket code
gnome-extension/tests/shell-smoke.sh  # Linux, the extension's menu in a test Shell
packaging/tests/install-test.sh       # Linux, the installer, the uninstaller and the package script
./packaging/build-deb.sh          # Linux
./packaging/macos/build-app.sh   # macOS, writes dist/Clio.app
```

The two scripts in `gnome-extension/tests/` test the clio Shell extension. Both build clio first, and neither uses your history, your settings or your clipboard.

- `run.sh` starts a throwaway clio with its own directories, its own D-Bus session and no display, and runs the extension's socket code (`client.js`) against it under `gjs`, without GNOME Shell. It checks the requests and their errors, that a late answer to an older request is dropped, that the extension finds a clio that starts, stops and starts again, and that clio makes or hides its tray icon to match. It needs `gjs` and `dbus-run-session`.
- `shell-smoke.sh` loads the extension in a throwaway headless GNOME Shell and operates its menu there with a virtual keyboard and pointer. It checks the focus on opening, the rows and pictures, search, the arrow and caret keys, the keys to delete and pin, a pointer resting on the list, the Enter key of the number pad, Russian, Dvorak and dead-key keyboard layouts, the Compose key, the rows below the history, turning the extension off and on, the lock screen, and clio stopping and starting. A run takes about 65 seconds. It needs `gnome-shell`, `gjs`, `dbus-run-session`, `dbus-daemon`, `gdbus` and `prlimit`, and exits with 2 before it starts anything if one is missing. With `--keep` it leaves its temp directory, with screenshots of the menu and the logs, and prints the path.
- `install-test.sh` runs `install.sh`, `uninstall.sh` and `packaging/build-deb.sh` in a temp directory, with a temp `HOME`, an empty environment, and stub commands in place of `cargo`, `systemctl`, `gnome-shell`, `gnome-extensions` and `gsettings`. It checks what is installed and removed, each `extension:` line of the summary, that an extension that was turned off stays off, the read-back of GNOME Shell's list, a copy that fails, and when a running clio is restarted or left alone. It takes about 20 seconds; `--keep` keeps the temp directory. It does not run a real GNOME Shell or a real systemd.

The Shell of the smoke test is fully separated from the session it is started from. It gets a clean environment with `HOME` and every `XDG_*` directory in one temp directory, its own D-Bus session bus, a second private bus in place of the system bus, settings in a file in the temp directory instead of dconf, and no Xwayland. The extension is installed there as a system extension, as the `.deb` installs it, with installing of extensions turned off, so that this Shell does not ask extensions.gnome.org about updates. Start a test Shell only through this script: with the real system bus, a second GNOME Shell registers itself as the session of the person logged in.

The tray-only build was verified on GNOME Shell 50.1 with Wayland and XWayland. The clio Shell extension's menu was exercised by `shell-smoke.sh` on GNOME Shell 50.1, in that headless Shell. The clio of the smoke test has no display, so it has no clipboard and refuses every copy. In a logged-in GNOME Shell 50.1 session, loading at login, the single icon, opening the menu, and a click on a text row reaching the clipboard were seen once, with clicks sent by a script; search and the keys have not been checked there. The storage and configuration tests pass without a desktop session. The macOS clipboard tests need a logged-in Mac session and use private pasteboards, so they do not touch your clipboard.
