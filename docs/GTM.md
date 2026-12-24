# clio go-to-market

## One sentence

clio keeps the last ten things you copied in the GNOME tray or the Mac menu bar; click one to put it back. Text, screenshots, pins, pause, local-only.

## Positioning

clio is the smallest useful clipboard history for GNOME. It does one job: recover something you copied recently without opening a window.

It is not CopyQ, GPaste, or Pano. Those offer search, many entries, scripting, or a full UI. clio deliberately offers ten items in the native tray menu, plus a search box and a shortcut on macOS, and nothing else. Lead with that difference instead of competing on features it does not have.

## Audiences

| Audience | What they care about | Message |
| --- | --- | --- |
| GNOME/Ubuntu users | Fast access, native tray, no extra window | Ten recent items in the tray; one click to reuse |
| Privacy-focused users | Local data, no account, no sync | SQLite on your disk; no network, no telemetry |
| Mac users who build from source | A small menu bar tool with a shortcut and search | Ten recent items, pictures included; ⇧⌘V opens the menu; about 5 MB binary, about 9 MB of memory after starting and 16 MB once the menu has been opened |
| Rust developers | Implementation choices | XWayland polling because GNOME exposes no data-control; `ksni` tray without GTK |
| Minimalists | Small footprint, few dependencies | On Linux: ~9 MB binary, ~9 MB idle memory; no webview |

## Launch assets required first

1. A real screenshot of the open tray menu. Present for macOS: `assets/macos-menu.png`, drawn by the running menu with sample items. Missing for GNOME, so do not launch in GNOME communities yet. Ideally also a 10–15 second GIF: copy text, open tray, click item, paste.
2. A README that opens with the product problem, not the stack. Already present.
3. A working install path for the audience you address: `.deb` and a sideloadable Flatpak bundle now. Flathub is blocked while the app is tray-only.
4. A tagged release with the `.deb` attached. Present: `v0.1.2`, for Linux only. The macOS version is not in a release yet.
5. An honest limitations section: no search or image previews in the Linux menu, XWayland dependency on Linux, ten items, plaintext.

## Channels and order

1. **GitHub release** — publish the release notes and asset. Done for `v0.1.2`.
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
> It keeps the last ten things you copied, text and images, in an ordinary menu. ⇧⌘V opens it, typing searches your whole text history, and Return copies the top result. You can pin or delete items from the keyboard. Everything stays in a SQLite file on your Mac: no account, no network, no telemetry. It uses about 9 MB of memory after starting, and about 16 MB once you have opened the menu.
>
> Limits: you have to build it yourself with `./install.sh`, because there is no notarized download. History is stored unencrypted. It does not paste for you, and search does not find images.
>
> MIT licensed: https://github.com/a7chax/clio. I would like to hear about anything it fails to capture.

## Metrics that matter

- Installs from the `.deb` and Flathub, not impressions.
- Repeat use after one week: history rows, tray opens if measurable, issue reports about capture gaps.
- Questions that repeat across threads. Each repeat is a missing README section.
- Crash or “tray disappeared” reports, especially after GNOME updates.

## What not to say

- Do not call it a Wayland clipboard manager without the XWayland caveat.
- Do not imply search, image previews or a shortcut on Linux, image search, encryption, sync, or auto-paste.
- Do not promise a Mac download. macOS users build it with `install.sh`; there is no notarized app.
- Do not compare it to Pelican without listing what Pelican has that clio does not.
- Do not post the same copy in five subreddits in one hour.
- Do not ask for stars. Ask for a test and a bug report.

## System prompt for marketing sessions

Use this when asking an agent to draft announcements, replies, or launch copy:

> You are the go-to-market assistant for clio, an MIT-licensed Rust clipboard history for the GNOME tray and the macOS menu bar. The product shows the ten most recent text and image items in a native menu, with image previews, text search and a shortcut that opens the menu on macOS only; clicking an item copies it back. It has no window, auto-paste, encryption, cloud, or telemetry. On Linux, capture uses `arboard` through XWayland with a 350 ms poll because GNOME 50.1 exposes no data-control protocol. Distribution is a Debian package, a no-sudo installer, and a sideloadable Flatpak bundle; on macOS, a source build that is not notarized.
>
> Write plain, specific copy with no promotional adjectives and no invented benchmarks. State limitations when they affect the claim. Do not describe the app as Wayland-native, encrypted, searchable on Linux, or a Pelican replacement. Follow community self-promotion rules and disclose authorship. Before drafting a launch post, confirm a real tray-menu screenshot or GIF exists. Prefer a short demo, one install command, and one honest limitation over a feature list.
