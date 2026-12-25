# clio GNOME Shell extension: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the GNOME top bar a clio menu with a search box, picture rows, and delete/pin keys, drawn by a small Shell extension that talks to the existing daemon.

**Architecture:** The extension (`gnome-extension/`, GJS) draws the menu and sends one JSON line per request over the daemon's unix socket. The daemon gains four Linux-only operations (`menu`, `autostart`, `settings`, `attach`) and hides its own tray icon while an `attach` connection is open, so there is always exactly one icon.

**Tech stack:** Rust 2021 (existing crates only), GJS ES modules for GNOME Shell 50 (`St`, `Clutter`, `Gio`, `PanelMenu`, `PopupMenu`), bash for packaging.

**Spec:** `docs/superpowers/specs/2026-12-25-gnome-shell-extension-design.md`. Read it first; its "Behavior" section is the acceptance list for Task 3.

## Global constraints

- Every new line of Rust is behind `#[cfg(not(target_os = "macos"))]`. Do not move, rename or change the body of anything macOS compiles. Widening visibility (`fn` to `pub(crate) fn`) is allowed.
- `Cargo.toml` and `Cargo.lock` gain no packages.
- Socket protocol changes only add: existing operations and reply fields stay exactly as they are.
- The extension never reads or writes the clipboard, never opens the database, never blocks: every socket call is asynchronous, has a timeout, and is cancelled in `disable()`. No timers or polling while the menu is closed.
- Extension id `clio@a7chax.github.io`; `shell-version` is `["50"]`; ten rows (`MENU_ITEMS`); pictures fit inside 340 × 40 logical pixels, keep their shape, are never enlarged.
- Do not touch the owner's live session: no `sudo`, no files under the real `~/.local/share/gnome-shell`, no `gsettings`/`dconf` writes, do not stop or start the running clio (pid may vary; it is `~/.local/bin/clio`), do not write the real clipboard. Throwaway daemons run with their own `XDG_*` directories, a private `dbus-run-session`, and `DISPLAY`/`WAYLAND_DISPLAY` unset.
- No commits: the owner commits. Leave the work in the tree on branch `feat/gnome-shell-extension`.
- `cargo test` and `cargo clippy --all-targets` pass before any task is reported done.

## Review focus

1. The daemon is not running, or dies while the menu is open: requests fail quietly, the icon hides, the plain tray is the fallback when the daemon returns without the extension, and nothing is logged in a loop. (Task 3 client test: kill the daemon, expect `Presence` false and a rejected `request`.)
2. Search text with `%`, `_`, `\`, quotes, emoji, or a pasted newline: sent as JSON, returns rows or "No matches", never an error row. (Task 1 test `menu_search_treats_special_characters_literally`.)
3. A thumbnail file that is missing or not an image: the row shows its text label. (Task 1 returns the path regardless; Task 3 row falls back; Task 5 seeds one broken thumbnail.)
4. Fast typing: a reply for an older search must not replace the rows of a newer one. (Task 3: generation counter; client test fires two requests and applies only the latest.)
5. `disable()` while the menu is open or a request is in flight (every screen lock): no callback touches a destroyed actor, the attach connection closes, the tray icon returns. (Task 3 client test: `destroy()` during a request rejects with a cancellation and calls nothing afterwards; Task 5 disables the extension in the headless Shell and checks the journal.)

---

### Task 1: Daemon operations `menu`, `autostart`, `settings`

**Files:**
- Create: `src/extension.rs` (Linux only; declared in `src/main.rs` as `#[cfg(not(target_os = "macos"))] mod extension;`)
- Modify: `src/tray.rs` (add one gated function; make `MENU_ITEMS` `pub(crate)`), `src/daemon.rs` (`handle_request`: three gated match arms; make `handle_request` `pub(crate)` for tests)
- Test: `#[cfg(test)] mod tests` in `src/extension.rs`

**Interfaces:**
- Produces, in `src/tray.rs`: `#[cfg(not(target_os = "macos"))] pub(crate) fn row_label(item: &Item) -> String` — the text of a row without `★`, leading spaces or `&` doubling: `sanitize(text, 66)` for text, `"Image  ·  {human_bytes}"` for images.
- Produces, in `src/extension.rs`: `pub fn menu(state: &Arc<AppState>, query: &str) -> anyhow::Result<serde_json::Value>` returning

  ```json
  {"items":[{"id":7,"kind":"text","label":"hello world","pinned":false,"thumb":null}],
   "paused":false,"autostart":false,"warning":null}
  ```

  `items` is `store.list(query, MENU_ITEMS)`; `thumb` is the absolute thumbnail path as a string for images, else null; `warning` is `state.watcher.last_error`.
- Socket operations: `menu` (arg = search text, missing arg = empty), `autostart` (toggles via `cli::toggle_autostart`, replies with the new boolean, calls `tray::sync_async`), `settings` (`cli::open_settings`, replies null).

- [ ] **Step 1: Write failing tests** in `src/extension.rs`, building state with `AppState::new(Paths::for_root(tmp), Store::open(..))` as `src/capture/macos.rs` tests do:
  - `menu_lists_pinned_first_with_labels_and_thumbs`: ingest text `"a\n  b"` and one PNG image, pin the text; assert order, `label == "a b"`, `pinned`, image `kind == "image"`, `label` starts with `"Image  ·  "`, `thumb` ends with `.png` and is absolute, text `thumb` is null.
  - `menu_search_filters_text_only`: query `"b"` returns only the text row; query `"zzz"` returns `items == []`.
  - `menu_search_treats_special_characters_literally`: ingest `"100% _done_ \\ \"q\" 🙂"`; queries `"%"`, `"_done_"`, `"\\"`, `"\""`, `"🙂"` each return it; query `"a\nb"` returns an `Ok` reply.
  - `menu_reports_paused_and_warning`: after `set_paused(true)` and setting `watcher.last_error`, both appear.
  - `menu_keeps_at_most_ten_rows`: 12 texts give 10 items.
  - `requests_reach_the_new_operations`: `handle_request` with op `menu` returns `ok` with an `items` array; with op `autostart` twice returns `true` then `false` (the autostart file is under the temp root).
- [ ] **Step 2:** `cargo test extension::` fails to compile (functions missing).
- [ ] **Step 3: Implement** `row_label`, `extension::menu`, and the three match arms.
- [ ] **Step 4:** `cargo test` and `cargo clippy --all-targets` pass.

### Task 2: `attach` and one icon

**Files:**
- Modify: `src/daemon.rs` (`AppState` gains gated field `pub attached: AtomicUsize`; `handle_connection` handles `attach`; the Linux main loop applies visibility), `src/extension.rs` (attachment guard), `src/tray.rs` (gated `set_visible`)
- Test: `src/extension.rs` tests

**Interfaces:**
- Consumes: Task 1's module.
- Produces: `extension::Attachment::new(state: Arc<AppState>) -> Attachment` — increments `state.attached` and calls `tray::sync_async`; `Drop` decrements and calls `tray::sync_async` again.
- Produces: `#[cfg(not(target_os = "macos"))] pub fn set_visible(visible: bool)` in `src/tray.rs` — calls `TrayIcon::set_visible` only when the value changes.
- Socket operation `attach`: the daemon replies `{"id":…,"ok":true,"data":null}`, then keeps the connection with no read timeout until the client closes it or sends anything. While `attached > 0` the tray icon is hidden. `MainCmd` gains no variant: in the Linux loop, `Refresh` becomes "if nobody is attached, rebuild the menu; then `set_visible(attached == 0)`".

- [ ] **Step 1: Write failing tests:** `attachments_are_counted` (two guards give 2, dropping one gives 1, dropping both gives 0, and each change sends `MainCmd::Refresh` on a test `main_tx`); `attach_holds_until_the_client_closes` (a `UnixStream::pair()`: run the connection handler on a thread, read the ok line, assert `attached == 1`, drop the client end, join, assert `attached == 0`).
- [ ] **Step 2:** tests fail.
- [ ] **Step 3: Implement.** The ordinary one-request path keeps its 5 s read timeout.
- [ ] **Step 4:** `cargo test`, `cargo clippy --all-targets` pass.
- [ ] **Step 5: Check the hidden icon on a private bus:** start a throwaway daemon under `dbus-run-session` (see Global constraints), attach with `gjs` or `python3`, and read the item's `Status` property with `busctl --user`: `Active` before, `Passive` while attached, `Active` after. If the property does not change, replace `set_visible` with removing and re-creating the icon and say so in the report.

### Task 3: The extension

**Files:**
- Create: `gnome-extension/metadata.json`, `gnome-extension/client.js`, `gnome-extension/extension.js`, `gnome-extension/stylesheet.css`, `gnome-extension/icons/clio-symbolic.svg`
- Test: `gnome-extension/tests/client-test.js`, `gnome-extension/tests/run.sh`

**Interfaces:**
- Consumes: the socket operations of Tasks 1 and 2 and the existing `copy`, `pin`, `unpin`, `delete`, `clear`, `pause`, `resume`, `quit`.
- Produces, in `client.js` (imports only `gi://Gio` and `gi://GLib`, so it runs under plain `gjs -m`):

  ```js
  export function socketPath()        // $XDG_RUNTIME_DIR/clio/sock
  export class Client {
      constructor(path = socketPath())
      request(op, arg = null)         // Promise<data>; one connection per request; 4 s timeout
      destroy()                       // cancels everything in flight
  }
  export class Presence {
      constructor(path, onChange)     // onChange(present: boolean), only on changes
      start()                         // attach now; watch the socket's directory for it to appear
      destroy()
  }
  ```

  `Presence` creates the socket's directory (mode 0700) if it is missing, monitors it with `Gio.FileMonitor`, and after a create event tries to attach at most three times, 250 ms apart. End of file on the attach connection means not present.
- Produces: `extension.js` with `export default class ClioExtension extends Extension` (`enable`, `disable`).

- [ ] **Step 1: Write `tests/client-test.js` and `tests/run.sh`.** `run.sh` builds the daemon, starts it under the isolation in Global constraints, runs `gjs -m tests/client-test.js <socket>`, and stops the daemon. The test asserts: `menu` replies with `items`, `paused`, `autostart`, `warning` keys; `pause` then `menu` shows `paused: true`; two overlapping `menu` requests both resolve and a generation check keeps only the later one; `Presence` reports true, then false after the daemon is killed, then true again after it is restarted; `request` rejects while the daemon is down; `destroy()` during a request rejects it and no callback runs afterwards. It prints `PASS` or the failed assertion and exits non-zero on failure.
- [ ] **Step 2:** run it; it fails because `client.js` does not exist.
- [ ] **Step 3: Implement `client.js`;** `tests/run.sh` prints `PASS`.
- [ ] **Step 4: Implement `extension.js`, `stylesheet.css`, the icon and `metadata.json`** to the spec's "Behavior" section. Points the spec and research pin down:
  - The indicator is a `PanelMenu.Button` added with `Main.panel.addToStatusArea(this.uuid, …)`; it is visible only while `Presence` is true.
  - Search row: `PopupBaseMenuItem({reactive: false, can_focus: false})` holding an `St.Entry` with hint `Type to search…`. Focus it from an `open-state-changed` handler connected after `addToStatusArea`. Clear the text on open.
  - Rows are a `PopupBaseMenuItem` subclass: a `★` label when pinned, then the picture or the label. Alt+BackSpace, Alt+Delete and Alt+P are handled in the row's key handler, return `Clutter.EVENT_STOP`, ignore repeats, and do not emit `activate`. After the change, list again and focus the row at the same index (the last row if the list got shorter, the entry if it is empty).
  - Any other key press on a row that produces a character, and BackSpace, moves focus to the entry and is delivered there.
  - Left and Right in the entry must not switch top bar menus.
  - Pictures: do not rely on `load_file_async(file, 340, 40, …)` alone; it stretches. Keep the aspect (`content_gravity` `RESIZE_ASPECT`, or compute the size from the image). Old thumbnails can be 256 × 152. A file that fails to load leaves the text label.
  - State rows: `Pause capture`/`Resume capture`, `Launch at startup` (check ornament when on), `Settings…`, `Clear history`, `Quit`; a disabled `⚠ {warning}` row under the history when `warning` is not null.
  - `disable()` destroys the indicator, the presence and the client, and cancels everything.
  - Check every Shell API you call against GNOME Shell 50.1's own JS, extracted from the installed Shell's resources into a scratch directory. An unrun sketch of the extension in the same scratch directory is useful as a starting point only.
- [ ] **Step 5:** `gjs -m` cannot import Shell modules, so check `extension.js` with `node --check` (copy to `.mjs`) for syntax, and re-run `tests/run.sh`.

### Task 4: Install, uninstall, package

**Files:**
- Modify: `install.sh`, `uninstall.sh`, `packaging/build-deb.sh`

- [ ] **Step 1: `install.sh` (Linux path only):** add `--no-extension`; copy `gnome-extension/{metadata.json,extension.js,client.js,stylesheet.css,icons/}` (not `tests/`) to `${XDG_DATA_HOME:-$HOME/.local/share}/gnome-shell/extensions/clio@a7chax.github.io/`; if `gnome-extensions` exists and GNOME Shell is version 50, turn the extension on for the next login (`gnome-extensions enable`, and if the Shell does not know it yet, add the id to `org.gnome.shell enabled-extensions` with `gsettings`, without duplicating it); otherwise skip with a one-line reason. Before starting, stop a running daemon (`"$BIN" quit`, ignore failure, wait until the socket is gone, at most 3 s) so the new binary runs. Update the usage text and the closing summary: say the search menu appears after logging out and in, and that until then the plain tray menu is used.
- [ ] **Step 2: `uninstall.sh`:** turn the extension off (`gnome-extensions disable`, ignore failure), remove the id from `enabled-extensions` if present, remove the directory.
- [ ] **Step 3: `packaging/build-deb.sh`:** install the same files to `/usr/share/gnome-shell/extensions/clio@a7chax.github.io/`; update the description and the `postinst` message with `gnome-extensions enable clio@a7chax.github.io` (after the next login). Keep `Recommends: gnome-shell-extension-appindicator`.
- [ ] **Step 4: Verify without touching the session:** `bash -n` on all three; run `install.sh --prefix <tmp> --no-start --no-autostart` with `HOME` and `XDG_DATA_HOME` pointing at a temp directory and with stub `gnome-extensions`/`gsettings`/`gnome-shell` scripts first in `PATH` that log their arguments; assert the files landed and the stubs were called as intended; run `uninstall.sh` the same way and assert they are gone. Run `packaging/build-deb.sh` if `dpkg-deb` is present and list the package contents.

### Task 5: Load it in a headless Shell

**Files:**
- Create: `gnome-extension/tests/shell-smoke.sh` (and a seeding helper if needed)

- [ ] **Step 1:** Under `dbus-run-session`, with every `XDG_*` directory and `HOME` pointing into a temp directory, start a throwaway daemon, copy the extension into `$XDG_DATA_HOME/gnome-shell/extensions/`, enable it in that private settings store, and start `gnome-shell --headless --wayland --virtual-monitor 1280x720` (flags from `gnome-shell --help` on this machine). Seed a few history rows, one image with a valid thumbnail and one with a broken thumbnail file.
- [ ] **Step 2:** Assert through `org.gnome.Shell.Extensions` on the private bus that the extension's state is ACTIVE and its error is empty, and that the Shell's output has no JavaScript error mentioning `clio`. Disable it and assert the same. If the Shell cannot start headless here, report exactly what happened; do not weaken the isolation to make it run.
- [ ] **Step 3:** If the open menu can be driven there (for example from a test-only script evaluated in that private Shell), open it and check: the entry has focus, rows match `menu`, a search narrows them, Alt+P and Alt+BackSpace change the store and leave the menu open, a screenshot shows a picture row. Report what was and was not checked.

### Task 6: Documents

**Files:**
- Modify: `AGENTS.md`, `README.md`, `docs/GTM.md`, `flatpak/io.github.a7chax.clio.metainfo.xml`, `docs/designs/clio.md`, `docs/designs/clio-implementation-notes.md`, `src/config.rs` (settings-file comment text only if it is Linux-visible and not macOS-compiled logic; otherwise leave it)

- [ ] **Step 1:** Apply the spec's "Documents that change" section. Every sentence about search, pictures or keys on GNOME says "with the clio Shell extension on GNOME 50" and that the Flatpak and other setups keep the plain list. Keep "no global shortcut on Linux". State that the extension runs inside GNOME Shell, so its memory is not in clio's figure; leave the measured numbers as they are until the owner's login check gives new ones, and mark them as measured before the extension.
- [ ] **Step 2:** README gets an "Extension" part under install: what it adds, the log-out step, the `.deb` enable command, the keys (Alt+BackSpace / Alt+Delete, Alt+P, Return, arrows), and how to go back to the plain menu (`gnome-extensions disable clio@a7chax.github.io`).
- [ ] **Step 3:** `git diff --stat` shows only the files listed; no claim from the "Forbidden" list in `AGENTS.md` appears without its qualifier.

### Finish

- [ ] `cargo test`, `cargo clippy --all-targets`, `gnome-extension/tests/run.sh`, and the Task 4 and Task 5 checks all pass, with output.
- [ ] A fresh review of the whole branch against the spec.
- [ ] Hand the owner the login checklist: install, log out and in, then check focus on open, typing, Return, arrows, Alt+BackSpace, Alt+P, a picture row, a single icon, and that disabling the extension brings the plain tray icon back. On a Mac: `cargo test`, `cargo clippy --all-targets`, open `Clio.app`.

---

## Changes during the build, 2026-12-25

The tasks above are the plan as written. This section lists what was built differently, and why. The spec has the same list with more detail on behavior.

- **Task 2, the tray icon.** Not built as "the icon exists and `Refresh` calls `set_visible(attached == 0)`". The icon is made lazily: clio starts without one and gives an extension 500 ms to attach (`ATTACH_GRACE` in `src/daemon.rs`; `icon_step` and `sync_icon` in `src/tray.rs`). An extension that attaches in that time keeps clio from making an icon while it stays. Later attaches hide the icon with `set_visible`; `run.sh` and `shell-smoke.sh` check that the icon goes and comes back. Why: an icon made at start showed next to the extension's for a moment at every login, and the AppIndicator extension logged errors for a menu it was still loading when the icon went. Do not "fix" this back to an eager icon. The Linux-only items in the shared `src/daemon.rs` and `src/tray.rs` are each behind `cfg(not(target_os = "macos"))`.
- **Task 3, client.** `client.js` also exports `LatestOnly`, which drops the answer to an older request. The plan's "generation check" lives there and is tested against a daemon that answers out of order. After the socket appears, `Presence` tries up to three times, 250 ms apart; that wait is the one timer that can run while the menu is closed.
- **Task 3, pictures.** Read with GdkPixbuf and shown through `St.ImageContent`, sized from the image itself. Not `load_file_async`, which stretches.
- **Task 3, check mark.** A `✓` label at the right end of the "Launch at startup" row, not the check ornament, which sits at the left. The row also has the accessible state "checked".
- **Task 3, typing on a row.** Handled once for the whole menu (`captured-event` on the menu), not in each history row, so it works on the control rows too. It also passes on dead keys, Compose, and the caret keys while a search is typed.
- **Task 3, rows.** Made without hover; a row takes the keyboard on real pointer motion only. With hover, a row that appeared under a resting pointer took the keyboard from the search box after every keystroke. The rows are destroyed on `menu-closed`, after the fade, not when closing starts, so the menu does not shrink while it fades.
- **Task 3, width.** `.clio-menu { width: 36em; }` in `stylesheet.css` keeps the menu's width while the rows change.
- **Task 3, keys.** Alt+P also matches the key in the US P position on layouts without Latin letters. Enter on the number pad copies a row.
- **Task 4, `install.sh`.** It respects an earlier disable: with the id in `disabled-extensions` it updates the files and turns nothing on. It reads that list and does not write it; `uninstall.sh` removes the id from both lists. After the `gsettings` fallback it reads the lists back and reports a write that did not arrive. `--no-extension` leaves an existing copy as it was. A failed copy is removed and the install continues. A clio run by systemd is restarted with `systemctl --user restart clio`; from a shell without `DISPLAY` any other running clio is left running and the two commands are printed.
- **Task 4, test.** The Step 4 check became a script that stays in the tree: `packaging/tests/install-test.sh`.
- **Task 5, seeding.** The seeding helper is `examples/shell_smoke_seed.rs`. Its code is Linux only, with a one-line empty `main` for macOS so that all targets still build there.
- **Task 5, isolation.** `shell-smoke.sh` also runs a private bus in place of the system bus, because with the real one a second Shell registers itself with GDM and logind as the session of the person logged in. It installs the extension and its driver as system extensions in the temp directory (`XDG_DATA_DIRS`), with `allow-extension-installation=false`, not under `$XDG_DATA_HOME` as Step 1 says, so the Shell does not ask extensions.gnome.org about updates. Settings are a keyfile in the temp directory. It needs `gnome-shell`, `gjs`, `dbus-run-session`, `dbus-daemon`, `gdbus` and `prlimit`.
- **Task 5, Step 3.** The open menu can be driven there, and the script does so with a virtual keyboard and pointer. A copy cannot be checked: that clio has no display and refuses every copy.
- **Task 6.** The documents also say that the 0.1.2 `.deb` does not contain the extension, and that the plain tray menu needs the AppIndicator extension.
- **Finish, still open:** the owner's login checklist, with a copy from the menu, and the checks on a Mac.
