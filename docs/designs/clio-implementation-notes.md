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
- On GNOME, search in the menu and thumbnails require a GNOME Shell extension, which this build does not include.

## macOS (2026-12-24)

Measured on macOS 27.3, Apple silicon, release build, with `footprint` and `vmmap -summary`. The images were 5120×2880, copied by a separate process to a private pasteboard.

| Probe | Result |
| --- | --- |
| Binary in `Clio.app` | 5 to 6 MB |
| Idle, ten menu items with four previews | 9 to 14 MB |
| A 5K PNG on the clipboard | 19 to 24 MB; macOS keeps the current item in clio's memory |
| A 5K TIFF on the clipboard | 51 to 56 MB, for the same reason |
| After then copying text | back to 9 to 14 MB |
| Peak while handling the TIFF | 166 to 182 MB |
| The same steps without `MallocSpaceEfficient=1` | 191 MB, and it stayed there |
| Menu images without `preferredImageVisibility` | not tested; the macOS 27 SDK header says they are typically hidden |
| Memory after opening the menu, with and without the search box | 16 MB and 13 MB; about 9 MB before it is first opened |
| 80 menu rebuilds after using the search box | one search box left in memory, no growth |
| Shortcut pressed with another app in front | menu opens; arrow keys and Escape reach it; the other app stays in front |
| Shortcut pressed while a menu is open | delivered only after it closes, unless a menu item has the same keys |
| Search box as an enabled menu item | loses the keyboard when another row is selected; as a disabled item it keeps it |
| Capture while the menu is open | menu stays open; the item appears the next time it opens |
| Clipboard permission prompt | not tested |
| Icon when `Clio.app` is opened and the process then calls `exec` | never appears; without `exec` it does |

## GNOME Shell extension (2026-12-25)

A decision, not a measurement. On 2026-12-25 the owner reversed the earlier rejection of a GNOME Shell extension (`clio.md`, "GNOME Shell extension indicator: Rejected"). On GNOME Shell 50 a clio Shell extension now draws the menu with a search box and thumbnails, which is the last item under "Open" above. The design is in [`../superpowers/specs/2026-12-25-gnome-shell-extension-design.md`](../superpowers/specs/2026-12-25-gnome-shell-extension-design.md).

The Linux figures under "Resource use" were measured before the extension. The extension runs inside GNOME Shell, so its memory is not part of clio's figure.
