# clio go-to-market

## One sentence

clio keeps the last ten things you copied in the GNOME tray or the Mac menu bar; click one to put it back. Text, screenshots, pins, pause, local-only.

## Positioning

clio is the smallest useful clipboard history for GNOME. It does one job: recover something you copied recently without opening a window.

It is not CopyQ, GPaste, or Pano. Those offer many entries, scripting, or a full UI. clio deliberately offers ten items in the tray menu. On macOS the menu also has a search box, picture rows and a shortcut that opens it. On GNOME 50 with the clio Shell extension it has the search box, picture rows and a fixed shortcut, Ctrl+Alt+V; the Flatpak and other setups keep the plain list. That is all. Lead with that difference instead of competing on features it does not have.

## Audiences

| Audience | What they care about | Message |
| --- | --- | --- |
| GNOME/Ubuntu users | Fast access, native tray, no extra window | Ten recent items in the tray; one click to reuse; with the clio Shell extension on GNOME 50, search and picture rows in the same menu, and Ctrl+Alt+V to open it |
| Privacy-focused users | Local data, no account, no sync | SQLite on your disk; no network, no telemetry |
| Mac users who build from source | A small menu bar tool with a shortcut and search | Ten recent items, pictures included; ⇧⌘V opens the menu; about 5 MB binary, about 9 MB of memory after starting and 16 MB once the menu has been opened |
| Rust developers | Implementation choices | XWayland polling because GNOME exposes no data-control; `ksni` tray without GTK |
| Minimalists | Small footprint, few dependencies | On Linux: ~9 MB binary, ~9 MB idle memory, measured before the Shell extension, which runs inside GNOME Shell and is not part of that figure; no webview |

## Launch assets required first

1. A real screenshot of the open tray menu. Present for macOS: `assets/macos-menu.png`, drawn by the running menu with sample items. Present for the clio Shell extension's menu on GNOME: `assets/gnome-menu.png`, taken on 25 December 2026 in a logged-in GNOME Shell 50.1 session with sample items. Missing for the plain GNOME tray menu, so a post about the plain menu, for Flatpak users for example, still needs its own picture. The GNOME screenshot must show the menu that the post promotes: the plain tray menu for a post about the plain menu, the clio Shell extension's menu for a post that mentions search, picture rows or the keys. It must be taken in a logged-in session. The pictures that `gnome-extension/tests/shell-smoke.sh` writes come from a headless test Shell and do not count. Not made yet, and optional: a 10–15 second GIF of copy text, open tray, click item, paste.
2. The owner's login check of the clio Shell extension, passed. Seen so far in a logged-in GNOME Shell 50.1 session, on 25 December 2026: the extension loads at login and shows the only clio icon, the menu opens with the search box, a pinned row and picture rows, and a click on a text row puts that text on the clipboard. The clicks were sent by a script. Nothing else has been checked there yet. That includes Ctrl+Alt+V, typing a search, Return, the arrow keys, Alt+BackSpace, Alt+P, copying a picture row, the rows below the history, the lock screen, and turning the extension off. Do not promote the menu until the owner has gone through those by hand.
3. A README that opens with the product problem, not the stack. Already present.
4. A working install path for the audience you address: `.deb` and a sideloadable Flatpak bundle now. Flathub is blocked while the app is tray-only. The `.deb` of `v0.1.2` does not contain the clio Shell extension, so a post that mentions the extension needs a later release, or must send readers to `install.sh`.
5. A tagged release with the `.deb` attached. Present: `v0.1.2`, for Linux only. It was built before the clio Shell extension existed and does not contain it. The extension is in packages built from the current tree and will be in the releases after `v0.1.2`. The macOS version is not in a release yet.
6. An honest limitations section: search, picture rows and the shortcut on GNOME only with the clio Shell extension on GNOME 50 and not in the Flatpak, XWayland dependency on Linux, ten items, plaintext.

## Channels and order

1. **GitHub release** — publish the release notes and asset. Done for `v0.1.2`, which has the plain tray menu only.
2. **Flatpak bundle** — distribute the sideload bundle. Flathub rejects tray-only applications, so it is not available until clio has a real window and development history.
3. **r/gnome** — closest audience. Read the subreddit rules; use a project/showcase post with the GIF.
4. **r/linux** — larger, stricter about self-promotion. Post as a project, not an ad.
5. **r/rust** — implementation angle; explain the XWayland and `ksni` choices.
6. **Hacker News Show HN** — weekday morning US Eastern. Title: “Show HN: clio – clipboard history in the GNOME tray”.
7. **Lobsters** — `linux`, `rust`, `release`.
8. **Mastodon / Bluesky** — `#GNOME`, `#Linux`, `#Rust`, `#FOSS`. Screenshot first, link second.
9. **GNOME Discourse** and **This Week in GNOME** — community update with the release link.
10. **Lemmy, Ubuntu Discourse, Fedora Discussion, Arch BBS** — only where the package or build instructions fit.
11. **r/macapps** — only once a Mac user can install without building, or with that limit in the first line. Read the self-promotion rules first.
12. **Directories** — AlternativeTo, LibHunt, relevant awesome lists via pull request.

## Launch sequence

1. Confirm the Flatpak bundle starts on a clean profile.
2. Add screenshot/GIF to the README and GitHub social preview.
3. Publish the release and update the repo About section.
4. Post to r/gnome and Mastodon on the same day.
5. Wait two or three days, collect the recurring questions, and fix the README or package issues they expose.
6. Post to r/linux, r/rust, and Show HN only after the first round is stable.

## Draft: macOS announcement

Not posted. The author posts it under their own account, and adapts it to each community.

> I wrote clio, a small clipboard history for the menu bar, in Rust. It started on GNOME and now runs on macOS too.
>
> It keeps the last ten things you copied, text and images, in an ordinary menu. ⇧⌘V opens it, typing searches your whole text history, and Return copies the top result. You can pin or delete items from the keyboard. Everything stays on your Mac, in a SQLite file and PNG files next to it: no account, no network, no telemetry. It uses about 9 MB of memory after starting, and about 16 MB once you have opened the menu.
>
> Limits: you have to build it yourself with `./install.sh`, because there is no notarized download. History is stored unencrypted. It does not paste for you, and search does not find images.
>
> MIT licensed: https://github.com/a7chax/clio. I would like to hear about anything it fails to capture.

## Draft: GNOME announcement

Not posted. The author posts it under their own account, adapts it to each community, and attaches `assets/gnome-menu.png`. Do not post it before the owner's login check under "Launch assets required first" has passed. It sends readers to `install.sh`, because the `v0.1.2` download does not contain the extension.

> I wrote clio, a small clipboard history for the GNOME top bar, in Rust.
>
> It keeps the last ten things you copied, text and images, in a tray menu. Clicking one copies it back. You can pause capture and clear the history from the same menu, and pin an item with `clio pin <id>` in a terminal. Everything stays on your disk, in a SQLite file and PNG files next to it: no account, no network, no telemetry.
>
> With the clio Shell extension on GNOME 50, the menu also has a search box for your whole text history, shows copied images as pictures, Alt+BackSpace and Alt+P delete and pin the highlighted row, and Ctrl+Alt+V opens the menu from any window. Without the extension, and in the Flatpak, the menu is the plain list.
>
> Limits: capture goes through XWayland with a 350 ms poll, because GNOME exposes no data-control protocol, so it is not Wayland-native. The shortcut cannot be changed, and clio does not paste for you. History is stored unencrypted. Search does not find images. The plain tray menu is drawn by the AppIndicator extension; on a GNOME without it, clio has an icon only while the clio Shell extension is on. The extension is for GNOME Shell 50 only, and you get it by building from source with `./install.sh` and then logging out and in; the 0.1.2 `.deb` and the Flatpak do not contain it.
>
> MIT licensed: https://github.com/a7chax/clio. I would like to hear where capture misses something, and how the extension behaves on your setup.

## Metrics that matter

- Installs from the `.deb` and Flathub, not impressions.
- Repeat use after one week: history rows, tray opens if measurable, issue reports about capture gaps.
- Questions that repeat across threads. Each repeat is a missing README section.
- Crash or “tray disappeared” reports, especially after GNOME updates.

## What not to say

- Do not call it a Wayland clipboard manager without the XWayland caveat.
- Do not mention search, picture rows, the delete and pin keys or the shortcut on GNOME without “with the clio Shell extension on GNOME 50”. Do not imply that the Flatpak has them.
- Do not say or imply that the `v0.1.2` download has the clio Shell extension. It is in `install.sh` and in packages built from the current tree.
- Do not promote the extension's menu before the owner's login check has passed, including search, the keys, the shortcut and a copy of a picture row.
- Do not say that the plain tray menu is always there when the extension is off. The AppIndicator extension draws it; on a GNOME without that, there is then no clio icon.
- Do not imply a shortcut on Linux without the extension, a configurable one, image search, a window, encryption, sync, or auto-paste.
- Do not give a Linux memory figure without saying that the extension runs inside GNOME Shell, so its memory is not part of clio's figure.
- Do not promise a Mac download. macOS users build it with `install.sh`; there is no notarized app.
- Do not compare it to Pelican without listing what Pelican has that clio does not.
- Do not post the same copy in five subreddits in one hour.
- Do not ask for stars. Ask for a test and a bug report.

## System prompt for marketing sessions

Use this when asking an agent to draft announcements, replies, or launch copy:

> You are the go-to-market assistant for clio, an MIT-licensed Rust clipboard history for the GNOME tray and the macOS menu bar. The product shows the ten most recent text and image items in a tray menu; clicking an item copies it back. On macOS the menu has image previews, text search and a shortcut that opens it. On GNOME 50 with the clio Shell extension turned on, the menu has the search box, picture rows, Alt+BackSpace and Alt+P to delete and pin, and Ctrl+Alt+V, which cannot be changed, to open the menu; the Flatpak, other GNOME versions and setups without the extension keep the plain list and have no shortcut. The extension runs inside GNOME Shell, so its memory is not part of clio's figure. It has no window, auto-paste, encryption, cloud, or telemetry. On Linux, capture uses `arboard` through XWayland with a 350 ms poll because GNOME 50.1 exposes no data-control protocol. Distribution is a Debian package, a no-sudo installer, and a sideloadable Flatpak bundle. The installer installs the extension, and so does a package built from the current tree; the `v0.1.2` release package does not contain it, and the Flatpak cannot install it. The plain tray menu is drawn by the AppIndicator extension, so without that there is no clio icon while the clio extension is off. On macOS, a source build that is not notarized.
>
> Write plain, specific copy with no promotional adjectives and no invented benchmarks. State limitations when they affect the claim. Do not describe the app as Wayland-native, encrypted, searchable on GNOME without naming the clio Shell extension and GNOME 50, or a Pelican replacement. Follow community self-promotion rules and disclose authorship. Before drafting a launch post, confirm a real screenshot or GIF exists of the menu the post promotes, taken in a logged-in session and not by the headless smoke test. Do not promote the extension's menu until the owner confirms that the login check has passed, including search, the keys, the shortcut and a copy of a picture row. Prefer a short demo, one install command, and one honest limitation over a feature list.
