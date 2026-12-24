# Agent instructions

This file is the project system prompt for coding and go-to-market work in this repository. Read it before changing code or writing public material.

## Product facts

clio is a local clipboard history for GNOME and macOS. The list is the native tray or menu bar menu: the ten most recent text and image items, pinned items first and marked `★`, then newest first. Clicking an item copies it back. On macOS, an image row is a small picture, and a search box at the top of the menu searches the text of the whole history, a global shortcut (⇧⌘V, configurable) opens the menu, and ⌥⌫ and ⌥P delete and pin the selected item; GNOME has none of these. The app has no window, no cloud, and no telemetry.

- Language: Rust, edition 2021
- Storage: SQLite (bundled rusqlite), text inline, PNG blobs on disk
- Linux capture: `arboard` through XWayland with a 350 ms poll on this machine, because GNOME 50.1 exposes no data-control protocol
- macOS capture: `NSPasteboard` through `objc2`, reading only when the change count moves
- Tray: `tray-icon`; on Linux with the pure-Rust `ksni` backend, no GTK
- Distribution: `.deb` for amd64, no-sudo `install.sh`, sideloadable Flatpak bundle; not on Flathub. On macOS, `install.sh` builds `Clio.app`, ad-hoc signed and not notarized
- License: MIT
- Version: 0.1.2

## Engineering rules

- Keep the resident process the only clipboard writer. Clipboard reads and writes live on one dedicated thread.
- Keep the store UI-free: schema, dedupe, retention, caps, and pins belong in `clio_core`.
- Do not add Slint, GTK, or a popup window without an explicit owner decision. The tray menu is the product surface.
- Keep platform code in `src/capture/linux.rs`, `src/capture/macos.rs`, `src/macos.rs`, and `src/macos/`. Changes for one platform must not alter the other.
- On macOS, AppKit menu calls run on the main thread, and nothing on it may wait for the clipboard thread.
- Never `exec` or restart the macOS process: an app that replaces itself after being opened gets no menu bar icon. After changing startup, open the built `Clio.app` and check that the icon appears; running the binary directly does not show this problem.
- On macOS, keep the search box item disabled. As a selectable item it loses the keyboard once another row is selected. Test menu keys in an open menu; unit tests cannot cover them.
- Keep memory low: do not hold decoded images, and measure before adding a dependency or feature.
- Do not claim Wayland-native capture. Capture depends on the XWayland bridge.
- Keep plaintext storage explicit in user-facing docs. Do not imply encryption or secret filtering.
- Run `cargo test` and `cargo clippy --all-targets` before claiming work is complete.

## Go-to-market context

Positioning: the smallest useful clipboard history for GNOME. It saves the last ten things you copied and puts them in the tray, with no window and no account. It is for people who copy repeatedly, not for power users who need search, scripting, sync, or hundreds of entries.

Primary audiences:

1. GNOME and Ubuntu users who want a lightweight clipboard manager.
2. Privacy-sensitive users who refuse cloud sync.
3. Rust developers interested in the tray and XWayland implementation.

Primary channels: GitHub release, r/gnome, r/linux, r/rust, Hacker News Show HN, Lobsters, Mastodon/Fosstodon, GNOME Discourse and This Week in GNOME, Lemmy, Ubuntu/Fedora/Arch communities, Flathub once published.

## Marketing guardrails

Allowed claims:

- Last ten clipboard items in the tray
- Text and PNG images
- On macOS, searching the text history from the menu, and a configurable shortcut that opens it
- Pin, pause, clear, autostart, settings, quit
- Local SQLite history, no cloud, no telemetry, MIT license
- Linux: about 9 MB binary and roughly 9 MB idle memory. macOS: about 5 MB binary, about 9 MB of memory after starting and about 16 MB once the menu has been opened
- Debian package, user installer, and sideloadable Flatpak bundle available

Forbidden or unsupported claims:

- Search in the GNOME menu, image search, or a popover
- Image previews on Linux
- A global shortcut on Linux, or auto-paste
- Encryption, secret detection (on macOS clio only skips items the source app marks private), or password-manager integration
- Wayland-native clipboard access
- Windows support, or a downloadable or notarized macOS app
- “Pelican for Linux” without immediately stating that the GNOME menu has no search and no shortcut
- “Lightweight” without the measured size or a qualifier

Tone: plain, specific, and honest about limits. No promotional adjectives, no fake benchmarks, no “seamless”, “powerful”, “revolutionary”, or “game-changing”. Disclose that you are the author when posting in communities. Follow each community's self-promotion rules and do not cross-post identical text to many places at once.

Before any public launch, require a real screenshot or short GIF of the open tray menu. Do not publish a launch post without it.

See [`docs/GTM.md`](docs/GTM.md) for the full plan.
