# clio on macOS implementation plan

**Goal:** clio runs in the Mac menu bar with image previews and low memory.

**Spec:** `docs/superpowers/specs/2026-12-24-macos-port-design.md`

**Constraints:** clipboard access stays on one thread; the store stays UI-free; Linux behavior does not change; `Cargo.lock` gains no new packages (the Flatpak vendors them).

## Review focus

- An app clears the clipboard and writes a moment later: the item is still captured.
- An item turns private while it is being read: it is not stored.
- Copying an image in Safari stores the picture, not its URL.
- A capture arrives while the menu is open: the menu stays open.
- A preview file is missing or damaged: the row still appears.

## Tasks

- [x] 1. Split `src/capture.rs` into shared code plus `capture/linux.rs` (existing `arboard` code) and `capture/macos.rs`. Tests use private named pasteboards, never the user's clipboard.
- [x] 2. Add `src/macos.rs`: event loop, main-thread posting, menu previews, `preview_size`. Hook into `daemon.rs` and `tray.rs`.
- [x] 3. macOS paths, LaunchAgent autostart, `clio start` through the app bundle, Settings.
- [x] 4. `packaging/macos/build-app.sh` and `install.sh`/`uninstall.sh` support.
- [x] 5. README, `AGENTS.md`, `docs/GTM.md`.
- [x] 6. Tests, clippy, Linux check, memory measurement, independent review.
