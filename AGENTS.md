# Agent instructions

This file is the project system prompt for coding and go-to-market work in this repository. Read it before changing code or writing public material.

## Product facts

clio is a local clipboard history for GNOME. The list is the AppIndicator tray menu: the ten most recent text and image items, newest first, pinned items marked `★`. Clicking an item copies it back. The app has no window, no search field, no thumbnails, no cloud, and no telemetry.

- Language: Rust, edition 2021
- Storage: SQLite (bundled rusqlite), text inline, PNG blobs on disk
- Capture: `arboard` through XWayland with a 350 ms poll on this machine, because GNOME 50.1 exposes no data-control protocol
- Tray: `tray-icon` with the pure-Rust `ksni` backend; no GTK
- Distribution: `.deb` for amd64, no-sudo `install.sh`, sideloadable Flatpak bundle; not on Flathub
- License: MIT
- Version: 0.1.2

## Engineering rules

- Keep the resident process the only clipboard writer. Clipboard reads and writes live on one dedicated thread.
- Keep the store UI-free: schema, dedupe, retention, caps, and pins belong in `clio_core`.
- Do not add Slint, GTK, or a popup window without an explicit owner decision. The tray menu is the product surface.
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
- Pin, pause, clear, autostart, settings, quit
- Local SQLite history, no cloud, no telemetry, MIT license
- About 9 MB binary and roughly 9 MB idle memory
- Debian package, user installer, and sideloadable Flatpak bundle available

Forbidden or unsupported claims:

- Search, thumbnails, previews, or a popover
- Global hotkey or auto-paste
- Encryption, secret detection, or password-manager integration
- Wayland-native clipboard access
- Cross-platform support or a macOS build
- “Pelican for Linux” without immediately stating the missing search and thumbnails
- “Lightweight” without the measured size or a qualifier

Tone: plain, specific, and honest about limits. No promotional adjectives, no fake benchmarks, no “seamless”, “powerful”, “revolutionary”, or “game-changing”. Disclose that you are the author when posting in communities. Follow each community's self-promotion rules and do not cross-post identical text to many places at once.

Before any public launch, require a real screenshot or short GIF of the open tray menu. Do not publish a launch post without it.

See [`docs/GTM.md`](docs/GTM.md) for the full plan.
