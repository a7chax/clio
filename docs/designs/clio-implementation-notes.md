# clio implementation notes — 2026-12-12

Evidence from the first build on the target machine. These notes record what was measured, not what was expected.

## Capture (M1)

| Probe | Result |
| --- | --- |
| `wl-clipboard-rs` watcher | Failed: `A required Wayland protocol (ext-data-control, or wlr-data-control version 1) is not supported by the compositor` |
| `wl-paste` one-shot | Works; reads the current selection through `wl_data_device_manager` |
| `wl-paste --watch` | Refuses: `Watch mode requires a compositor that supports the wlroots data-control protocol` |
| `arboard` text read through XWayland | Works |
| `arboard` image read through XWayland | Works; RGBA image returned |
| Text capture after `wl-copy` | Stored once, visible in `clio list` |
| PNG capture after `wl-copy --type image/png` | Stored as a blob and thumbnail |
| Copy-back of text | `wl-paste --no-newline` returned the stored text |
| Copy-back of PNG | `wl-paste --type image/png` returned a valid 320×200 PNG |

Conclusion: on this GNOME 50.1 session, the data-control protocol is absent. XWayland via `arboard` is the working capture path. The implementation polls every 350 ms and owns clipboard writes from one thread. The data-control path can return if GNOME exposes it.

## Tray (M0)

The earlier Slint window was removed after the owner chose a Pelican-style tray list. The native AppIndicator menu cannot host a search field or custom thumbnail rendering, so the menu itself is the list.

| Probe | Result |
| --- | --- |
| StatusNotifierItem registration | Registered as `org.kde.StatusNotifierItem-<pid>-1` |
| Host queries | GNOME's AppIndicator host called `GetAll`, `GetLayout`, `AboutToShow`, and `GetGroupProperties` |
| Menu content | Recent items, pin marker, image row, Pause, Launch at startup, Settings, Clear history, Quit |
| Menu item click | Copied the selected text back to the clipboard |
| Pause toggle | Label changed to `Resume capture`, check state changed, `clio status` reported paused |
| Menu refresh after capture | Newest item appeared without restarting the daemon |

The tray uses `tray-icon`'s pure-Rust `ksni` backend. GTK is not linked.

## Resource use

Release build (stripped, 9.3 MB binary), idle: about 9 MB RSS and 0.3% average CPU over 37 seconds. The CPU cost comes from the 350 ms XWayland poll. Debug build before the tray-only removal was 178 MB RSS.

The release build and the tray-only UI were measured after the first implementation commit; binary size is from `ls -lh target/release/clio`.

## Open

- Release binary size and idle RSS/CPU measurement.
- AppIndicator behavior across GNOME upgrades.
- Clipboard bridge behavior for applications that do not sync to XWayland.
- Search and thumbnails require a GNOME Shell extension, which this build does not include.
