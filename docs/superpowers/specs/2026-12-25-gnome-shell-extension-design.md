# The macOS menu on GNOME, through a clio Shell extension: design

Status: approved by the owner on 2026-12-25.

> **Update (2026-12-25).** The owner then asked for a shortcut. The extension now opens and closes the menu with Ctrl+Alt+V, held only while it is connected to clio. That replaces the lines below that rule out a global shortcut on Linux. Without the extension there still is none, and there is still no auto-paste.

## Intent

Make the GNOME tray menu behave like the macOS menu: a search box at the top, image rows shown as pictures, and keys that delete and pin the highlighted row while the menu stays open. Everything stays in the tray. There is no new window, and no global shortcut.

## Goals

- On GNOME Shell 50, the clio menu in the top bar has the search box, picture rows and delete/pin keys described under "Behavior".
- A click on the icon opens the menu at once. Today the menu waits for the double-click time (400 ms here).
- The Rust process stays the only clipboard reader and writer and the only code that opens the database.
- Where the extension is not loaded, clio works as it does today, with one tray icon and the plain list.
- macOS behavior and code paths are unchanged.

## Non-goals

- A global shortcut on Linux, and auto-paste.
- A popup window, GTK, Slint or egui.
- Making Linux capture follow the macOS rules (skipping items marked private, ignoring the clipboard at startup, JPEG-only images). These are capture changes and can follow separately.
- Improving the plain tray menu (small icons, Pin/Delete submenus).
- Publishing on extensions.gnome.org, and the licence question that comes with it.
- Shipping the extension in the Flatpak. A Flatpak cannot install a Shell extension.
- GNOME versions other than 50. None could be tested.
- A version bump or a release. The owner releases separately.

## Anti-goals

- Two clio icons in the top bar.
- No icon at all after the extension stops loading, for example after a GNOME upgrade.
- Extension code that blocks GNOME Shell. A blocking call there freezes the whole desktop.
- Work in the extension while the menu is closed: no timers and no polling.

## Constraints

- GNOME draws the current menu from a plain list that clio sends (StatusNotifierItem and dbusmenu, rendered by `ubuntu-appindicators`). That list cannot hold a text box, passes no key presses to clio, draws a row picture as an icon of about 16 px, and closes on every activation. This was read from the extension and GNOME Shell 50.1 source on the owner's machine, not observed in an open menu.
- GNOME Shell loads only JavaScript extensions, and it scans for them once, when the session starts. A newly installed or updated extension needs a log-out and log-in on Wayland.
- After a clio upgrade the old extension code runs against the new daemon until the next login. Changes to the socket protocol must therefore only add things.
- `AGENTS.md` says platform changes must not alter the other platform. `src/tray.rs` is shared and cannot be compiled for macOS on this machine, so new Linux code goes into Linux-only modules and `tray.rs` changes as little as possible.
- `AGENTS.md` asks for low memory and for a measurement before a feature is added.

## Approaches

1. **Richer plain tray menu.** Rust only. Gives 16 px icons and Pin/Delete submenus that close the menu. No search and no keys, so it does not meet the intent.
2. **clio GNOME Shell extension (chosen by the owner on 2026-12-25).** The only way to have search, pictures and keys inside the tray menu. Costs: a second language, a log-out after install, no Flatpak support, and a retest for each GNOME release. This reverses the "GNOME Shell extension indicator: rejected" row in `docs/designs/clio.md`.
3. **Popup window** (egui, GTK4 or hand-drawn X11). Rejected by the owner: everything must be in the tray.

## Behavior

What the menu looks like:

```
┌────────────────────────────────┐
│ 🔍 Type to search…             │
│ ★ a pinned item                │
│   some copied text             │
│   [ picture of a copied image ]│
│   …up to ten rows              │
│ ⚠ a capture problem, if any    │
│ ────────────────────────────── │
│ Pause capture                  │
│ Launch at startup            ✓ │
│ Settings…                      │
│ Clear history                  │
│ Quit                           │
└────────────────────────────────┘
```

- **Rows:** the same ten rows as macOS: pinned first and marked `★`, then newest first. Text labels are the same as today's (whitespace collapsed, cut at 66 characters). "No history yet" when the history is empty.
- **Picture rows:** an image row is only its picture, read from the thumbnail file, fitted inside 340 × 40 logical pixels, keeping its shape and never enlarged. A pinned picture row keeps its `★`. Its text label (`Image · 2.8 KiB`) is the accessible name. If the file is missing or cannot be loaded, the row shows the text label.
- **Search:** the box has the keyboard when the menu opens. Typing replaces the rows with up to ten matches from the whole text history, using the same search as macOS (`Store::list`). "No matches" when nothing matches. The menu keeps its width while the rows change. The search is empty again the next time the menu opens.
- **Return** in the box with a non-blank search copies the top result and closes the menu. With a blank search it does nothing.
- **Up and Down** move between the box and the rows. Left and Right move the caret in the box and do not switch to a neighbouring top bar menu. Escape closes the menu.
- **Typing while a row is highlighted** goes to the search box. GNOME has one keyboard focus, and a pointer resting on a row takes it, so without this the search would stop working whenever the pointer is over the menu.
- **Alt+BackSpace or Alt+Delete** deletes the highlighted row. **Alt+P** pins or unpins it. The rows are listed again with the current search and the menu stays open. A held key acts once. With no row highlighted, Alt+P does nothing and Alt+BackSpace does what the text box does with it.
- **Click or Return on a row** copies it and closes the menu.
- **Other rows:** "Pause capture" / "Resume capture", "Launch at startup" with a check mark when on, "Settings…", "Clear history", "Quit". They do what the tray menu rows do today. A capture problem that the daemon reports is shown as a disabled `⚠` row below the history, as on macOS.
- **Icon:** a monochrome clio icon in the top bar, shown only while the extension is connected to a running daemon. "Quit" stops the daemon, so the icon goes away, as today.

Differences from macOS that are intended:

- After a delete or pin, the highlight stays at the same position in the list. macOS loses the highlight. (My call: on GNOME the highlight is the keyboard focus, and it has to be somewhere.)
- The keys are Alt+BackSpace and Alt+P. They are the same physical keys as ⌥⌫ and ⌥P.

## Decisions

- **Division of work:** the extension draws the menu and sends requests. The daemon does everything else, including building the row labels, so the two menus cannot drift apart.
- **Transport:** the existing unix socket, `$XDG_RUNTIME_DIR/clio/sock`, one JSON line per request. A request takes about 0.65 ms (measured from gjs against the running daemon, 112 items), so one request per keystroke is fine. The extension drops replies that are older than the latest request.
- **New socket operations** (the existing ones stay as they are):
  - `menu`, with the search text as argument: returns the rows (`id`, `kind`, `label`, `pinned`, `thumb` as an absolute path or null) and the state the menu needs (`paused`, `autostart`, `warning`). One request fills the whole menu.
  - `autostart`: toggles login autostart, as the tray row does.
  - `settings`: opens the settings file, as the tray row does.
  - `attach`: see the next point.
- **One icon, by connection:** the extension keeps one connection open with `attach`. While at least one such connection is open, the daemon hides its own tray icon. When the connection closes, for any reason, the daemon shows the tray icon again. So the plain menu comes back by itself when the extension is disabled, crashes, is not installed, or stops loading after a GNOME upgrade. Hiding uses the tray library's `set_visible(false)`; the research read this path in source but did not run it, so the builder confirms it and otherwise removes and re-creates the icon.
- **Daemon started later:** at login the Shell usually starts before clio. The extension watches the socket's directory with a file monitor and attaches when the socket appears. This is an event, not a poll.
- **Refreshing:** the extension asks for `menu` when the menu opens, on each change of the search text, and after each delete or pin. The rows are built on open and destroyed on close. There is no push from the daemon.
- **Never block:** every socket call in the extension is asynchronous, has a timeout, and is cancelled in `disable()`. `disable()` also runs at every screen lock, so it must remove everything the extension created.
- **Where the code lives:** `gnome-extension/` at the repository root holds `extension.js`, `metadata.json`, `stylesheet.css` and the icon. No build step. The extension's id is `clio@a7chax.github.io`, and `shell-version` lists only `50`.
- **Rust side:** every new line of Rust is compiled for Linux only (`cfg(not(target_os = "macos"))`): the four new operations, the attach counting, and hiding the tray icon. The label functions stay in `src/tray.rs` and are only made visible to the daemon, so the tray menu and the `menu` operation share them without moving code that macOS compiles. (My call: macOS cannot be compiled on this machine and there is no CI, so a Mac build break would go unseen.)
- **Install:**
  - `install.sh` copies the extension to `~/.local/share/gnome-shell/extensions/clio@a7chax.github.io/`, turns it on for the next login, and tells the user to log out and in. `--no-extension` skips this. `uninstall.sh` removes it and turns it off.
  - `install.sh` also restarts a running daemon. Today it leaves the old one running, and the old one would not know the new operations.
  - The `.deb` ships the extension in `/usr/share/gnome-shell/extensions/`. A package cannot turn it on for a user, so the README gives the one command (`gnome-extensions enable clio@a7chax.github.io`) to run after the next login. It keeps recommending the AppIndicator extension for the plain menu.
  - The Flatpak is unchanged and keeps the plain menu.
- **Owner's machine:** the installed clio is a build from 13 December with a "Show previews…" window that is not in the repository. Installing this work replaces it, and that window goes away. Its source is in no branch, so the builder copies `~/.local/bin/clio` aside before the install replaces it.

## Testing

- **Rust:** unit tests for the new operations through `handle_request`, which needs no socket: `menu` with and without a search (order, labels, star, thumbnail path, state), `autostart`, and attach counting. `cargo test` and `cargo clippy --all-targets` must pass.
- **Protocol from JavaScript:** a `gjs` script that starts a throwaway daemon with its own `XDG_*` directories and runs the extension's socket code against it, without a Shell.
- **In a Shell:** the builder tries a headless GNOME Shell on a private D-Bus session with throwaway `XDG_*` directories, so it cannot touch the real session, settings or history. At the least this must show that the extension loads and enables without errors. Whether the open menu can be driven there is not known.
- **By the owner:** typing, focus, keys and pictures can only be judged in an open menu. After the build, the owner logs out and in and goes through a short checklist. Until then the work is reported as built but not seen running.
- **On a Mac, by the owner, before merging:** `cargo test`, `cargo clippy --all-targets`, then open the built `Clio.app` and check that the icon and menu still work. The Linux gating is meant to make this a formality, but nothing on this machine can prove it.
- **Memory:** after that login, GNOME Shell's memory is compared with the extension on and off, and the daemon's memory and binary size are measured again. The README gets the measured numbers.

## Documents that change

The owner's approval of this design covers these changes:

- `AGENTS.md`, product facts: on GNOME 50 with the clio Shell extension turned on, the menu has the search box, picture rows, and Alt+BackSpace / Alt+P; without it the menu is the plain list. Linux has no global shortcut.
- `AGENTS.md`, engineering rules, new: the extension in `gnome-extension/` is the only JavaScript; it only draws the menu, never touches the clipboard or the database, does all I/O asynchronously, and does nothing while the menu is closed. Socket protocol changes only add. The "no Slint, GTK or popup window" rule stays.
- `AGENTS.md`, claims: search, picture rows and the delete/pin keys on GNOME become allowed only together with "with the clio Shell extension on GNOME 50". Still forbidden: a global shortcut on Linux, image search, a popover or window, these features in the Flatpak, and any memory figure that leaves out that the extension runs inside GNOME Shell.
- `AGENTS.md`, positioning: "not for power users who need search" loses "search", because both platforms now have it. (My proposal.)
- `README.md`, `docs/GTM.md`, the Flatpak metainfo, the package description and the settings-file comment: the lines that say the GNOME menu has no search, previews or keys.
- `docs/designs/clio.md` and `docs/designs/clio-implementation-notes.md`: a note that the Shell extension decision was reversed, with the date.

## Left to the builder

- How the extension is split into classes and files, and the CSS.
- How a picture is loaded in the Shell. Note from the research: asking the texture cache for 340 × 40 stretches the picture unless the actor keeps its aspect.
- The exact JSON of `menu`, as long as fields are only ever added.
- How the daemon keeps the `attach` connection (today each connection serves one request with a 5 second read timeout).
- Drawing the monochrome icon from the existing one.
- What the headless Shell test can cover.

## Risks

- **Not seen running yet.** Focus on open, keys in the box, and the hidden tray icon come from reading source. The first login with the extension may show problems that need another round.
- **Each GNOME release** needs a retest and a new entry in `shell-version`. Until then the extension does not load and the plain menu is used.
- **A bug in the extension runs inside GNOME Shell.** The extension is kept small, asynchronous and idle while closed to limit that.
- **Two experiences on Linux.** Flatpak users, other GNOME versions, and anyone who has not turned the extension on keep the plain menu. Public text must say so.

## Changes during the build, 2026-12-25

The text above is the design as approved. This section lists what was built differently, and why. Where the two differ, the code and this section are right.

- **The tray icon is made late, not hidden at once.** "One icon, by connection" says the daemon hides its icon while an extension is attached. Built: clio makes no tray icon when it starts. It waits 500 ms (`ATTACH_GRACE` in `src/daemon.rs`) for an extension to attach. If one does, no icon is made while it stays. Otherwise the icon is made after the 500 ms, hidden on a later attach, and shown again when the connection ends. Why: at a login the Shell runs first, and an icon made at once showed next to the extension's icon for a moment; the AppIndicator extension also logged an error for each row of a menu it was still loading when the icon went. Do not change this back to an icon made at start. The cost is that a clio without an extension shows its icon half a second later.
- **The fallback needs the AppIndicator extension.** The anti-goal "no icon at all after the extension stops loading" holds only where the AppIndicator extension draws the plain tray icon. On a GNOME without it there is no clio icon while the clio extension is off or not loading. The README says so.
- **While the menu is closed** the extension keeps its attach connection and a file monitor on the socket's directory. It does not poll. There is one timer: after the socket appears, a failed attach is tried again up to two times, 250 ms apart. "No timers" above is not exact for that case.
- **Pictures** are read with GdkPixbuf and shown through `St.ImageContent`, not through the texture cache. The research note was right that the texture cache stretches. Reading the file itself gives the picture's real size, from which the row computes its own, and a file that fails to load leaves the text label.
- **The check mark** of "Launch at startup" is a `✓` label at the right end of the row, as in the sketch. The Shell's own check ornament sits at the left. The row has the accessible state "checked" while it is on.
- **Typing while a row is highlighted** is caught on the whole menu, not on the history rows only, so it also works while "Pause capture" or another control row has the keyboard. Beyond characters and BackSpace, it passes on dead keys and the Compose key, and Left, Right, Home and End while a search is typed. With an empty search, Left and Right on a row still switch to the neighbouring top bar menu.
- **Rows have no hover.** The line "a pointer resting on a row takes it" no longer describes the menu. A row takes the keyboard when the pointer moves over it. A row that appears under a pointer at rest does not. Why: the rows are made again after each typed character and after a delete or pin, and with hover the row under the pointer took the keyboard from the search box each time, so Return copied that row and not the top match.
- **Rows are destroyed after the fade.** "Destroyed on close" became: destroyed when the menu has finished closing (`menu-closed`). Destroyed earlier, the menu shrank while it faded out.
- **Menu width** is fixed at 36em in `stylesheet.css`. That is how "the menu keeps its width" is met. A label of 66 characters usually fits; a wider one ends in an ellipsis.
- **Alt+P** is matched by the letter. On a layout without Latin letters, such as Russian, it is matched by the key in the place of P on a US keyboard. Tried with Russian only. Going by the place alone would give Dvorak a second P key. In the search box Alt+P types nothing.
- **Enter on the number pad** on a row copies it, like Return.
- **Older replies** are dropped by `LatestOnly` in `client.js`, which `run.sh` tests against a daemon that answers out of order.
- **A screen reader** is given "Pinned: " before the name of a pinned row.
- **The seeder.** The smoke test fills its history with `examples/shell_smoke_seed.rs`, through the store code the daemon uses. It is an example so that it is built with existing crates and is not part of the binary. Its code is Linux only; for macOS it has a one-line empty `main`, so that `cargo clippy --all-targets` still builds there. This has not been compiled on a Mac yet.
- **`install.sh` respects an earlier disable.** If the id is in GNOME Shell's `disabled-extensions`, as it is after `gnome-extensions disable`, the files are updated and nothing is turned on. `install.sh` reads that list and never writes it. `uninstall.sh` takes the id out of both `enabled-extensions` and `disabled-extensions`, so an install after an uninstall turns the extension on. After writing `enabled-extensions`, `install.sh` reads the lists back, because `gsettings` reports success for a write that was lost.
- **`install.sh`, further:** with `--no-extension` an existing copy is left as it was. A copy that fails is removed, and the install goes on. A running clio is not replaced from a shell without `DISPLAY`, where the new one could not capture; the installer prints the two commands instead. A clio run by the systemd user unit is restarted with `systemctl`.
- **The smoke test** went further than "loads and enables without errors": it operates the open menu with a virtual keyboard and pointer. Two things were added to its isolation. It runs a second private bus in place of the system bus, because with the real one a second Shell registers itself with GDM and logind as the session of the person logged in. And it installs the extensions as system extensions in the temp directory, with installing turned off, because for an extension in the user's directory the Shell may ask extensions.gnome.org about updates.
- **The `.deb`.** Packages built from this tree contain the extension. The released 0.1.2 package was built before it and does not. No version was bumped.
- **Still open:** the owner's login check, a copy from the extension's menu reaching the clipboard, the memory measurement, and the check on a Mac.
