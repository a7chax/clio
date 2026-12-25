# clio — Concept Brief

> **Implementation update (2026-12-12).** The owner replaced the popup design with a Pelican-style native tray menu after review. The implemented build has no Slint window and no shortcut: the AppIndicator menu itself lists the ten most recent items. GNOME 50.1 was measured to expose no data-control protocol, so capture uses `arboard` through XWayland with polling. See `clio-implementation-notes.md` and the repository README. Decisions in this brief that conflict with that update (popup focus, Slint, shortcut, data-control) are superseded.

> **Update (2026-12-25).** The owner reversed the "GNOME Shell extension indicator: Rejected" row of the alternatives table. On GNOME Shell 50 a clio Shell extension now draws the tray menu, with a search box, picture rows, and keys to delete and pin. The resident process still does all capture and storage, and there is still no popup window. The extension also opens the menu with Ctrl+Alt+V, which the owner asked for afterwards; without the extension there is no global shortcut. The design is in [`../superpowers/specs/2026-12-25-gnome-shell-extension-design.md`](../superpowers/specs/2026-12-25-gnome-shell-extension-design.md). The rest of this brief is left as written.

* **Author:** nevermind
* **Date:** 2026-12-12
* **Mode:** BRAINSTORM
* **Target:** `/home/nevermind/Personal/clio` (empty directory, no repository)
* **Primary environment:** GNOME Shell 50.1, Wayland session, XWayland present

---

## 1. Overview

### 1.1 The problem

A clipboard holds one item. Each new copy destroys the previous one. A link, a command, a paragraph, or a screenshot is often needed again minutes later, and by then it is gone. clio keeps a searchable local log of what was copied so that content can be found and copied again.

clio is a personal tool for one person on one GNOME Wayland machine. It is not a team tool, a sync service, or a cross-platform product in this cycle. macOS is a later port and must not shape the first version. The first version succeeds if it is used every day on this machine.

The owner has chosen the original full feature scope for v1: text and images, pins, pause, tray, and settings, alongside search, copy, delete, and a user-bound shortcut. The reviewers argued for a smaller text-only first release; those cuts are recorded as alternatives, not adopted. The owner also chose one resident process rather than a daemon plus a separate popup process, so the tray and the popup share a process and two event loops.

What "local-only" means here: no network calls, no telemetry, no cloud. It does **not** mean encrypted, filtered, or hidden from other programs running as the same user. The database is a plaintext log of everything copied. That fact belongs in the product's own documentation.

### 1.2 Reviewer provenance

The first synthesis pass could not spawn nested reviewers because the harness limits subagent depth to one. It wrote a draft applying the six lenses itself and labelled every entry "not run." That draft was not a review.

The parent then spawned six reviewers in fresh contexts, in parallel. All six completed and read the draft cold. Their reports were deduplicated into this brief. Where they disagree, the disagreement is shown instead of averaged away.

| Lens | Status | Headline |
| --- | --- | --- |
| Design critic | ran | The clipboard-serving lifecycle is unstated; the unfocused popup is a data-safety bug |
| Crate and integration | ran | `wl-clipboard-rs` and the `wl-paste` CLI share one protocol dependency; they are not independent fallbacks |
| YAGNI / zoom-out | ran | The project's necessity was never tested against existing managers; the two-process split is not forced |
| Naive reader | ran | The problem statement and the load-bearing terms are missing; four clipboard names are used interchangeably |
| Implementation readiness | ran | Focus thresholds conflict; schema, IPC, paths, and lifecycle decisions are still open |
| Structural | ran | Overview contradicts decisions; two decision registers; required alternatives missing |

### 1.3 Measured environment

| Fact | Value | Consequence |
| --- | --- | --- |
| Desktop | GNOME Shell 50.1, Wayland | No global hotkey, no self-focus, no cursor-anchored windows |
| XWayland | `DISPLAY=:0` | X11-only tools can run through a compatibility bridge |
| Tray host | `ubuntu-appindicators` enabled | A tray host exists; v1 uses it, at the cost of GTK3 in the process |
| `wl-clipboard` package | not installed | CLI-based capture cannot run until installed |
| `xclip` / `xsel` | not installed | No X11 CLI fallback installed |
| `clipboard-rs` | Linux support documented as X11-only | On this desktop it reaches the clipboard only through XWayland |
| C toolchain | not checked | `rusqlite` with `bundled`, Slint, and GTK3 all need a build gate |
| Toolchain | rustc / cargo 1.96.0 | Fine |

### 1.4 The decisions that actually determine the project

1. Can a GNOME custom shortcut deliver keyboard focus to a resident process's window on Wayland, and what happens to keystrokes when it does not?
2. Can GTK's tray main loop and Slint's event loop coexist in one process without deadlocks or crashes?
3. Which clipboard protocol does mutter expose, and does it support text and images without an external package?
4. Who owns the selection after a copy, and can that owner keep serving pastes while it writes to SQLite or decodes an image?
5. Does any existing clipboard manager already meet the daily-use goal?

---

## 2. Analysis

Severity: blocking, major, minor. Findings are merged across lenses; a finding marked "consensus" was raised independently by at least three reviewers.

### 2.1 Blocking findings

#### B1. Capture availability is one gate, not two paths

Consensus. The draft treated `wl-clipboard-rs` as the preferred path and the `wl-paste` CLI as its fallback. Both depend on a data-control-family protocol from the compositor (`wlr-data-control-unstable-v1` or `ext-data-control-v1`). If mutter exposes neither, both fail together. The fallback is not redundancy.

The CLI is also lossy for images. `wl-paste --watch` takes a command, not a stream, and runs that command per selection change. Without `--type`, it prefers text and emits the first advertised type when no text exists. It cannot return the MIME *set* for one event; a second query reads the current selection and can pair bytes with the wrong type. `wl-paste` also appends a trailing newline unless `-n` is passed, which changes stored text and hashes.

Consequence: run one protocol probe. If data-control works, use `wl-clipboard-rs` with text and images. If it does not, capture on GNOME requires a GNOME Shell extension, which is a different project with GJS and Shell-version maintenance. If only the CLI can work, treat it as a text-only diagnostic path, not a full backend.

#### B2. An unfocused popup is a data-safety bug, not a cosmetic defect

Consensus. If the popup maps without focus, the user's search keystrokes go to whatever still has focus: a terminal, a chat window, an editor. An earlier gate ("focused in 9 of 10 attempts") would pass while accepting that branch. The gate must test where keystrokes land when focus is denied, not only the success rate.

The activation path is not fully unknown. A GIO-based launcher, which is how GNOME runs custom shortcuts, may export `XDG_ACTIVATION_TOKEN` to the spawned command. winit is believed to read that variable for the first window. Test the environment variable before designing an API-based fallback. This is an assumption until run.

Focus also does not imply stacking. A focused window can still map beneath the active window. M0 must test focused **and** topmost, in that order.

With one resident process, the window is either hidden and raised, or destroyed and recreated on toggle. Raised hidden windows are the harder case for focus; recreating a window inside a running Slint event loop is unverified. M0 compares both.

#### B3. Clipboard ownership requires a live serving loop, not merely a live process

The draft said a short-lived process that sets the clipboard is broken. That is too absolute: `wl-copy` forks a server that keeps serving after the invoking command exits. The real rule is that the process owning the selection must keep dispatching the toolkit's event queue.

The failure the draft missed: if the owner blocks on a SQLite write, a mutex, image decoding, or a tray callback, a paste request from another application stalls or fails. Clipboard serving must run on its own thread or event loop, from a pre-fetched byte buffer, and must never share a lock with database, image, or tray handlers.

Two consequences must be documented: process death destroys the current selection, and a failed copy must not take ownership before the bytes are validated. Otherwise the user's previous clipboard is gone and the paste yields nothing.

#### B4. The retention rule defended the wrong key

Consensus. The draft's schema listed `created_at_ns` but ordered and evicted by `last_seen`, which was not a column. Dedupe updated recency, so an item copied periodically stayed at the top forever. That includes the ordinary life of a password or token: recopy it weekly and the retention window never expires it. The one privacy mitigation the brief committed to was defeated by its own eviction key.

Correct rule: retention expires unpinned items by `created_at`, not by recency. `last_seen` orders the list only. Pinned items never expire. Dedupe updates `last_seen` and moves the row to the top without resetting `created_at`.

#### B5. Popup lifecycle is undefined

Consensus. "Toggle" was never defined for a window that exists only while visible or remains hidden between uses. Missing: what closes the popup (Escape, click outside, focus loss, second toggle), what happens when the shortcut key repeats, whether the list refreshes live while open, and what happens if eviction deletes a blob the open list is rendering.

A single-popup latch is required. Toggle either shows the window or asks the live popup to close. The open list reads a snapshot and resolves clicks by item id. Blob deletion is deferred while a popup session is open. Keyboard operation (arrows, Enter, Escape, type-to-filter) is part of v1, not polish.

#### B6. The build surface has no gate and several missing dependencies

Implementation. The stack names libraries but not versions or build requirements. `rusqlite` with `bundled` needs a C compiler. Slint with winit and femtovg needs EGL/GLES, xkbcommon, fontconfig, and `pkg-config`; `.slint` files need `slint-build`. GTK3 and AppIndicator need development headers for `tray-icon`. `wl-clipboard-rs` was absent from the dependency list. `blake3` (or another hash), `serde_json` for IPC framing, and a logging crate are also absent.

Also unresolved: K9 said "no `image` on the hot path" while thumbnails were generated on capture. Slint's default image formats pull the `image` crate into the tree regardless. There is a third renderer option (software) that avoids the GL runtime and may be smallest. None of this is decided by argument; M0.0 is a build-and-run gate.

#### B7. GTK tray and Slint window share one process

The owner chose one resident process with tray and popup. On Linux, `tray-icon` requires GTK initialization and a GTK main loop; Slint's winit backend owns its own event loop and expects the main thread. Putting both in one process without a deadlock, a crash, or a thread-affinity violation is unverified.

The likely arrangement: Slint on the main thread, GTK and the tray on a dedicated thread running `gtk::main()`, capture and clipboard serving on their own threads, database behind a mutex or channel. Every call into GTK must stay on the GTK thread; every call into Slint must go through its event loop. M0.3 is a tray/window coexistence gate before any product UI work.

### 2.2 Where the reviewers disagree, and how the owner settled it

#### Two-process split versus one resident process — owner chose one process

The design critic accepted the split but demanded a serving lifecycle. The YAGNI reviewer rejected the split as unforced: one resident process can own capture, database, clipboard, and UI. The owner chose the single process. The costs and open questions are now explicit: GTK and Slint must coexist (B7); a raised hidden window may not take focus (B2); and the service must not block its clipboard thread on any other subsystem (B3). If M0 shows the single process cannot focus or cannot run both toolkits, the fallback is the daemon plus ephemeral popup, recorded in the alternatives table.

#### Self-capture suppression

The design critic kept a write-token suppression rule. The YAGNI reviewer called it a non-problem: dedupe turns the process's own write into an update of the existing row, and capture never writes back, so there is no loop. Decision: no suppression state machine. If a reorder is observed in M3, add a one-line `last_written_hash` skip.

#### Pins, images, and pause — owner kept all three

The original proposal listed pins and images as MVP. The YAGNI reviewer deferred both to M5 and cut pause. The owner chose full scope: pins, images, and pause are v1. The costs are real and staged: image capture adds MIME handling, blob files, thumbnails, a total-byte cap, and disk-pressure behavior; pins add a column, eviction exemption, and UI; pause adds persisted state, a command, and a tray item.

#### Existing managers

Only the YAGNI reviewer raised this, but it is the top-level question. GPaste, Pano, cliphist with fuzzel or rofi, and CopyQ all do clipboard history on Linux. Compatibility with GNOME 50.1 is unverified. A one-day trial is cheaper than M0–M3 and answers whether the project should exist in its current shape.

The honest counter-argument: Pano and GPaste depend on GNOME Shell extensions that break across Shell upgrades; CopyQ is a large Qt application; cliphist has no built-in UI and needs the external `wl-clipboard` package plus a picker. A small owned tool can be lighter and tailored. That is plausible, not measured.

### 2.3 Fact corrections

| Claim | Correction | Basis |
| --- | --- | --- |
| `wl-paste --watch` streams content | It takes a command and re-runs it per change | Documented |
| Default type is text | Prefers text; emits the first advertised type when none exists | Documented |
| `wl-paste` preserves text exactly | Appends a newline unless `-n` is passed | Documented |
| The CLI exits when the selection clears | Likely keeps waiting; an offer with no MIME types and empty payloads is the case to handle | Believed, needs probe |
| CLI and library are independent fallbacks | Same protocol dependency | Believed, high |
| `clipboard-rs` watcher is event-driven | Linux watcher is polling-based, which conflicts with the idle goal | Believed, medium |
| A process that sets the selection and exits is broken | A forked server may keep serving; the owner must keep dispatching events | Documented (`wl-copy` design) |
| `tray-icon` is light | Pulls GTK3, dev headers, an AppIndicator library, and a second main loop | Believed, high |
| AppIndicator has a primary click on GNOME | Any click opens the menu | Documented |
| XDG autostart restarts a crashed daemon | It does not; a systemd user unit with `Restart=` is the supervision mechanism | Documented |
| `flock` is available in std | It is not; binding the unix socket is the cheaper single-instance lock | Documented |
| Encryption destroys SQLite full-text search | False for SQLCipher; the real objection is key custody and the wrong attacker | Documented |
| Stopping the process is a safe backup step | It destroys the current clipboard; use `VACUUM INTO` then copy blobs as a superset | Documented |
| Several clipboard managers use an XWayland popup workaround | Unsupported, and likely false; GPaste and CopyQ use a Shell extension on GNOME Wayland | Belief, needs citation |

### 2.4 Privacy and threat model

Plaintext capture with no filtering remains the chosen posture, but the earlier version was incomplete. The corrections:

* Retention by `created_at` is the mitigation that works. Recency-based eviction lets recopied secrets live forever.
* Pause is part of v1: `clio pause` and `clio resume`, a tray item, state persisted, reported by `clio status`. Copies made while paused are not recorded.
* Any process running as the same user can read the database and drive the unix socket. That includes poorly confined Flatpak applications with home access. Use mode 0600 on the socket, 0700 on data directories, and a `SO_PEERCRED` uid check. Say this in the documentation.
* Password managers clear the clipboard after a few seconds. That does not help if clio captures inside the window. Pause is the practical answer.
* Screenshots of sensitive data are stored as opaque images and are the worst case: unsearchable, unreadable, and hard to spot among thumbnails.
* Encryption at rest is rejected for key custody and threat-model reasons, not because it breaks search.
* Logs must never contain clipboard content. Log hash prefixes, kinds, and byte sizes only.

### 2.5 Other major findings

* Search must be defined: case-insensitive Unicode substring over text only, images only on empty query, newest first. Slint lists must be virtualized with a query limit.
* Backup must be `VACUUM INTO` first, then copy the blob directory so the blob set is a superset of the row set. A stopped process destroys the clipboard.
* Eviction must run before the write that trips a limit, keep a free-space reserve, and surface a degraded state. Otherwise a screenshot habit fills the disk and degrades the desktop.
* Capture supervision needs exponential backoff and a terminal degraded state, not an instant respawn loop. Health must be visible in the popup and in `clio status`.
* The GNOME shortcut runs with the session PATH, which often lacks `~/.cargo/bin` and `~/.local/bin`. Use an absolute `Exec=` path or install the binary in a PATH directory, or the shortcut silently does nothing.
* The CLI surface is undefined: `daemon`, `toggle`, `status`, `pause`, `resume`, `delete <id>`, `clear`, `path`, `--version`. Exit codes: 0 ok, 2 usage, 3 process down, 4 storage.
* First run, empty history, missing process, invalid config, corrupt database, disk full, and copy failure all need defined surfaces. The popup is the error channel; stdout does not exist under autostart.
* Capture fidelity is asymmetric: a selection can advertise text, HTML, RTF, and file lists. v1 stores one type per item and replays one type. HTML-only or spreadsheet flows will lose formatting. Declare this inside G5 or store a bounded MIME set.
* The primary selection (middle-click buffer) is out of scope. Capturing it would flood history and interact with self-capture.
* IME support in Slint's text field is unverified. Test CJK composition in M3 or scope it out.
* Images need a MIME allowlist (`image/png`, `image/jpeg`), a per-item cap, a total-byte cap, a hash of the raw bytes, and thumbnails generated lazily in the popup. A re-encoded image is a different hash; dedupe will not catch re-saves.
* Tray menu actions that destroy data (Clear History) need a confirmation surface. A tray click cannot be undone; the confirmation belongs in the popup or a small dialog.
* Launch-at-startup is a tray/settings action that writes or removes an XDG autostart file, plus a systemd user unit for restart-on-crash. Both paths must be documented and idempotent.

### 2.6 Ranked objections

1. The project's necessity was never tested against existing managers. (YAGNI)
2. Capture is a single protocol gate; the CLI is not an independent fallback. (Crate)
3. An unfocused popup sends keystrokes into other applications. (Design)
4. The serving loop, not just process lifetime, keeps paste working under load. (Design, Crate)
5. Retention expired by recency, not creation time, defeating the privacy rule. (Design, Implementation, Comprehension)
6. GTK tray and Slint share one process with two event loops. (Design, Crate, Implementation)
7. The popup has no open, close, duplicate, or keyboard contract. (Design, Implementation, Structural)
8. Images add schema, blob, thumbnail, disk-pressure, and MIME work that a text-only first release avoids. (YAGNI, Design, Implementation)
9. The build surface and dependency list are incomplete. (Implementation, Crate)
10. The Overview explained the stack but not the problem; load-bearing terms were undefined. (Comprehension)

---

## 3. Goals vs. Non-Goals

### 3.1 Goals (v1)

| ID | Goal | Testable as |
| --- | --- | --- |
| G1 | Capture new clipboard text exactly once | One day of use: N new copies made, N rows observed; duplicates update recency; paused, oversized, and skipped items are counted and excluded |
| G2 | Survive restarts and reboots | Copy text and an image, restart, reboot, both still present and copyable |
| G3 | Open a focused, topmost, search-ready popup from one shortcut | M0 provisional: 18/20 per mechanism. Release: 99/100 consecutive attempts, focused in the search field and on top, measured by typing without clicking |
| G4 | Search history | Case-insensitive Unicode substring; empty query lists newest first; results honor the item limit |
| G5 | Copy an item back without breaking the clipboard | Single click; bytes validated before ownership; paste into another app succeeds after the popup closes; failed copy leaves the previous clipboard intact; single-type fidelity documented |
| G6 | Delete and expire history | Explicit delete removes row and blob; unpinned items older than the retention window are deleted at startup and after each capture; count and byte caps enforced before insert |
| G7 | Survive source-app exit | Copy from app X, quit X, item still in history and pasteable |
| G8 | Low idle cost | Zero wakeups per second when idle; under 0.1% CPU averaged over 24 hours; one resident process; RSS target fixed at M4 |
| G9 | Local-only | No Internet sockets; AF_UNIX and local files only; data directories 0700, socket 0600 |
| G10 | Visible health | `clio status` reports running/paused, watcher age, last capture time and kind, dropped count, paths; popup shows a degraded banner; logs exclude content |
| G11 | Capture, display, and replay images | PNG and JPEG captured up to the per-item cap; thumbnail renders without decoding the full image in the list; copy-back preserves bytes and type; pinned images survive retention and caps |
| G12 | Pin and unpin items | Pin from the popup; pinned items survive restart, retention sweep, count cap, and byte cap; unpin returns the item to normal eviction |
| G13 | Pause and resume capture | `clio pause`/`resume` and a tray item; state survives restart; copies made while paused are absent; `clio status` reports the state |
| G14 | Tray icon and menu | Icon appears on this GNOME with the AppIndicator extension; menu offers Show, Pause/Resume, Clear History, Settings, Quit; each action works without opening the popup |
| G15 | Settings and launch-at-startup | Config file parsed with defaults and warnings; launch-at-startup toggle creates and removes the autostart entry idempotently; changes take effect at the documented time |

### 3.2 Non-goals (decided)

| ID | Non-goal | Reason |
| --- | --- | --- |
| N1 | Registering a global hotkey on Wayland | Impossible without a Shell extension; the user binds a GNOME shortcut |
| N2 | Auto-paste into the previously focused app | Wayland forbids input synthesis without portals or `uinput` |
| N3 | Popup at the cursor | No global cursor position on Wayland |
| N4 | Windows support | Outside the single-user target |
| N5 | macOS in this cycle | Later port; no abstraction is built for it now |
| N6 | Secret classification or filtering | No source-app identity on Wayland; heuristics are lossy |
| N7 | Encryption at rest | Key custody and wrong-attacker problem; SQLCipher would work but is not worth it |
| N8 | Cloud sync or telemetry | Violates the premise |
| N9 | Multi-user or multi-seat | Personal tool |
| N10 | Auto-installing the shortcut via `gsettings` | Mutates the user's desktop settings |
| N11 | A settings application window | Config is a TOML file opened in the default editor; only launch-at-startup is a direct tray action |
| N12 | Tray primary-click action on GNOME | The protocol does not expose one; clicking opens the menu |
| N13 | Primary selection capture | Floods history; separate semantics |
| N14 | FTS5, `tokio`, and image decoding on the capture path | Not needed at this scale; decode belongs in the popup, lazily |
| N15 | Multi-type capture and replay in v1 | HTML/RTF fidelity is a later improvement; one type per item |

---

## 4. Alternatives Weighed

| Area | Option | Verdict | Reason | Reversal cost |
| --- | --- | --- | --- | --- |
| Product | Build clio | Pending trial | Owner wants an owned, lightweight tool; necessity not yet proven | — |
| Product | cliphist + fuzzel/rofi | Trial first | Wayland-native, small, no new UI; needs `wl-clipboard`; no built-in UI; pin support unclear | Low |
| Product | Pano (GNOME extension) | Trial first | GNOME-native history and UI; Shell-extension maintenance | Low |
| Product | GPaste | Trial first | Mature GNOME manager; extension dependency | Low |
| Product | CopyQ | Trial first | Turnkey, images, pins; large Qt dependency | Low |
| Capture | `wl-clipboard-rs` | Preferred, gated | In-process API, full MIME set, no OS package; needs data-control | Low |
| Capture | `wl-paste --watch` CLI | Text-only fallback | Same protocol dependency; newline handling; racy type discovery; external package | Low |
| Capture | `clipboard-rs` via XWayland | Rejected as primary | X11-only, polling watcher, compatibility bridge | Low |
| Capture | `arboard` | Rejected | X11-centric, no advantage for images | Low |
| Capture | GNOME Shell extension | Contingent, different project | Only path if data-control is absent; GJS and Shell-version maintenance | High |
| Hotkey | GNOME custom shortcut → `clio toggle` | Chosen | User owns the binding; no runtime grab | Low |
| Hotkey | `global-hotkey` | Rejected for Wayland | No compositor support | Low |
| Hotkey | Auto-bind via `gsettings` | Rejected | Mutates user settings | Low |
| Hotkey | D-Bus activation only | Contingent | Solves start-on-demand, not focus | Low |
| Process | One resident process, tray + Slint window | Chosen by owner | Fewest IPC surfaces; owner accepts GTK/Slint coexistence risk | Medium |
| Process | Resident daemon + ephemeral popup | Fallback | Keeps toolkits apart; adds IPC, cold start, versioning | Medium |
| Process | Daemon + detached selection helper | Rejected | Same serving problem with an extra process | Low |
| UI | Slint, winit backend | Chosen | Mandated; smallest dependency surface with the right renderer | Medium |
| UI | Slint software renderer | Candidate at M0.0 | No GL runtime, plausibly smallest; unmeasured | Low |
| UI | GTK4 / libadwaita for the popup | Rejected | Heavy dependencies; focus still needs a token | Medium |
| UI | Tauri | Rejected | Webview stack, large binary | High |
| UI | egui | Rejected | Immediate-mode list and IME limits | Medium |
| UI | winit + custom text | Rejected | Rebuilds a toolkit | High |
| Tray | `tray-icon` (GTK3 + AppIndicator) | Chosen by owner | Matches the original scope; costs a second toolkit and a GTK loop | Low |
| Tray | No tray | Rejected by owner | Owner wants tray actions; the shortcut alone was not enough | Low |
| Tray | GNOME Shell extension indicator | Rejected | Shell-version maintenance | Medium |
| Storage | SQLite, text inline, images as files | Chosen | Atomic writes, `UNIQUE(hash)`, `LIKE`, restart survival, inspectable | Medium |
| Storage | SQLite BLOBs for images | Rejected | Bloats the database and backups | Medium |
| Storage | JSON / JSONL | Rejected | Whole-file rewrite or compaction; no query | Low |
| Storage | Files plus custom index | Rejected | Reimplements a database | Low |
| Storage | FTS5 | Deferred | `LIKE` is enough at this scale | Low |
| Platform | Linux/GNOME Wayland only | Chosen | One user, one machine | Low |
| Platform | Linux X11 first | Rejected | Not the target session | Medium |
| Platform | All three platforms | Rejected | Three tray/hotkey/path stories for no present benefit | High |
| Platform | macOS-first | Rejected | Not the user's machine | High |
| Secrets | Plaintext, no filtering, retention by age | Chosen | Matches the owner's decision; cheap mitigation | Low |
| Secrets | Pause command and tray item | Chosen by owner | Cheap real mitigation; also a daily-use control | Low |
| Secrets | Content heuristics | Rejected | Lossy both ways | Low |
| Secrets | Encryption | Rejected | Key custody, wrong attacker | Medium |
| Retention | Keep forever | Rejected | Unbounded retention is the actual privacy failure | Low |
| Retention | Age window + count cap + byte cap | Chosen | No timer; sweep at startup and after capture | Low |
| Retention | Recency-keyed eviction | Rejected | Recopied secrets never expire | Low |
| Behaviour | Click-to-copy, close, no paste | Chosen | Least surprise; no input injection | Low |
| Behaviour | Auto-paste | Rejected | Needs portals or `uinput` | Low |
| Behaviour | Cursor-anchored popup | Rejected | No global cursor position | Low |
| Behaviour | Single-type capture and replay | Chosen for v1 | Simple; loses HTML/RTF fidelity | Medium |
| Settings | TOML file opened in the default editor | Chosen by owner | Smallest surface; launch-at-startup is the only direct tray action | Low |
| Settings | Small Slint settings window | Rejected | More UI to build; the file already holds the values | Low |
| Settings | Tray checkboxes for every setting | Rejected | Poor fit for numeric limits, paths, and shortcut instructions | Low |

---

## 5. Key Decisions & Staging

### 5.1 Decided

| ID | Decision |
| --- | --- |
| K1 | Linux/GNOME 50 Wayland is the only v1 platform; no macOS/Windows abstraction |
| K2 | One capture path after M1. `wl-clipboard-rs` if data-control is available; otherwise text-only CLI or renegotiate. No dual runtime paths |
| K3 | v1 includes text and images. Text inline in SQLite; image bytes as content-addressed files; thumbnails lazy in the popup; per-item and total-byte caps |
| K4 | SQLite; `UNIQUE(hash)`; dedupe updates `last_seen`; retention expires by `created_at`; pins exempt from retention and caps |
| K5 | Tray is in v1 with Show, Pause/Resume, Clear History, Settings, Quit. Settings opens the TOML file in the default editor; launch-at-startup is a separate tray action; edits apply on restart |
| K6 | No `global-hotkey`. The user binds a GNOME shortcut to an absolute `clio toggle` command; autostart is required for capture |
| K7 | The process that owns the selection keeps serving it on a dedicated thread, off the database, image, and tray paths. The popup never takes ownership and exits |
| K8 | Click-to-copy copies and closes; no auto-paste; no cursor placement |
| K9 | Plaintext, no encryption, no filtering, no cloud, no telemetry. Retention, pause, and `clio clear` are the controls; same-user access is documented |
| K10 | No `tokio`, no FTS5, no image decode on capture. Thumbnails are lazy in the popup |
| K11 | Paths: `$XDG_CONFIG_HOME/clio/config.toml`, `$XDG_DATA_HOME/clio/history.db`, `$XDG_DATA_HOME/clio/blobs/`, `$XDG_RUNTIME_DIR/clio/sock`, `$XDG_STATE_HOME/clio/clio.log` |
| K12 | CLI: `daemon`, `toggle`, `status`, `pause`, `resume`, `delete`, `clear`, `path`, `--version`; exit codes 0/2/3/4 |
| K13 | Validate bytes before acquiring the selection. On failure, leave the previous clipboard intact and return an error the popup renders |
| K14 | Single popup latch; second toggle closes the live popup; the list is a snapshot; blob deletion waits for the popup to close |
| K15 | Backup is `VACUUM INTO` followed by a blob directory copy (superset of rows). Never stop the process to back up |
| K16 | Logs never contain clipboard content |
| K17 | Start with a build gate: C compiler, Slint deps, GTK3/AppIndicator headers, pinned versions, `Cargo.lock` |
| K18 | One resident process owns capture, database, clipboard, tray, and window. Slint runs on the main thread; GTK runs on a dedicated thread; no cross-thread toolkit calls |
| K19 | Pins are a column and a popup action; pinned rows are exempt from retention and both caps |
| K20 | Pause persists across restarts; command, tray item, and `clio status` all report the same state |
| K21 | Image capture accepts PNG and JPEG only; other image types are skipped and counted; re-encoded images are separate items |
| K22 | Single-instance lock is a bound unix socket, not a PID file; stale sockets are detected by a failed connect, then unlinked |
| K23 | Settings: the tray item opens `config.toml` in the default editor; launch-at-startup is a separate tray action; config edits apply on restart |

### 5.2 Open decisions

| ID | Question | Resolve by |
| --- | --- | --- |
| O2 | Does an existing manager already meet the daily-use goal? | One-day trial of cliphist + fuzzel, Pano, GPaste, CopyQ on GNOME 50.1 |
| O4 | Defaults: 500 items, 1 MiB per text item, 32 MiB per image, 256 MiB total, 7-day retention, free-space reserve | Owner confirmation at M2 |
| O5 | Does `XDG_ACTIVATION_TOKEN` reach the shortcut command, and does the Slint window use it? | M0.1 environment dump and focus test |
| O6 | Does mutter expose `ext-data-control-v1`, `wlr-data-control-unstable-v1`, or neither? | M1 protocol probe; single gate |
| O7 | Does `wl-paste` exit or wait when the selection clears? Does it store empty payloads? | M1 CLI branch only, if used |
| O8 | Slint software renderer versus femtovg: size, EGL dependency, text quality | M0.0 build and run |
| O9 | IME composition and arbitrary-script font fallback in the Slint search field | M3 CJK and emoji input test |
| O11 | GTK tray loop and Slint loop coexistence: dedicated thread, crash behavior, shutdown order | M0.3 |
| O12 | Resident hidden window raise versus destroy/recreate for focus and stacking | M0.2 |
| O13 | Clear History confirmation surface: popup dialog, GTK dialog, or CLI only | M4 |

### 5.3 Assumptions register

| ID | Assumption | Resolve by |
| --- | --- | --- |
| A1 | GNOME retains the last selection after the source client exits | M1 |
| A2 | mutter exposes a data-control protocol usable by `wl-clipboard-rs` | M1 |
| A3 | A GNOME custom keybinding exports `XDG_ACTIVATION_TOKEN` to its command | M0.1 |
| A4 | XWayland bridging carries `image/png` faithfully | M1 alternative probe |
| A5 | Slint's winit backend reads the activation token for the first window | M0.2 |
| A6 | `wl-paste --watch` behavior on empty or cleared selections | M1 CLI branch |
| A7 | `wl-clipboard-rs` serves copies without requiring a separate runtime or tokio | M1 API probe |
| A8 | `rusqlite` bundled, Slint, and GTK3 build on this machine with the installed toolchain | M0.0 |
| A9 | `ubuntu-appindicators` remains enabled on this GNOME version | M0.3 |
| A10 | The GNOME shortcut sees the binary's install path | M0.1 |
| A11 | Slint can show a hidden window or map a new window on a later event-loop iteration | M0.2 |
| A12 | A systemd user unit can import `WAYLAND_DISPLAY` and `XDG_RUNTIME_DIR` | M4 |
| A13 | GTK can run its main loop on a non-main thread while Slint owns the main thread | M0.3 |
| A14 | `tray-icon` works under the enabled AppIndicator extension without a Shell restart | M0.3 |
| A15 | Wayland image selections expose PNG or JPEG without conversion | M1 |

### 5.4 Staging

| Stage | Scope | Exit criterion | Evidence |
| --- | --- | --- | --- |
| **M-1** | Trial existing managers on this machine: cliphist + fuzzel, Pano, GPaste, CopyQ | Each either meets daily use or is rejected for a recorded reason; owner confirms build versus adopt | Written comparison, one day |
| **M0.0** | Toolchain and build gate: pinned crates, `Cargo.lock`, C compiler, GTK3/AppIndicator headers, Slint window and tray icon build; test femtovg and software renderer | Window and tray appear; build requirements known | Build log, screenshot, measured binary size |
| **M0.1** | Bind a GNOME custom shortcut to a marker command; dump environment; verify `XDG_ACTIVATION_TOKEN` and PATH | Shortcut fires the command and the env is recorded | `gsettings` value, env dump, invocation log |
| **M0.2** | Focus and stacking: resident hidden-window raise versus destroy/recreate, success and failure branches | 18/20 focused and topmost per mechanism; failure branch documented; latency recorded | 20-row log, screen capture, typed-character proof |
| **M0.3** | Toolkit coexistence: GTK tray thread plus Slint window; tray actions while capture and clipboard serving are busy; shutdown and restart | No deadlock, no cross-thread crash; menu actions respond under load | Thread dump, tray action log, restart test |
| **M0.4** | Serving lifecycle: copy from clio, paste elsewhere while the process writes to SQLite and decodes a thumbnail; kill the process | Paste succeeds under load; failure mode documented | Functional test log |
| **M1** | Capture gate: one protocol probe; text, PNG, JPEG, rapid copies, source-app exit, empty selection, watcher death | Text and images captured; rapid-copy window defined; source-exit behavior recorded; restart works | M1 run log with chosen type per event |
| **M2** | Core: schema v1 (`user_version`), text and image rows, blobs, pins, pause state, dedupe, created-at retention, count and byte caps, config parse, paths, corrupt-DB handling; headless tests | `cargo test -p clio-core` green without a display; restart survives; eviction respects pins | Test output, schema dump, blob integrity check |
| **M3** | Popup: virtualized mixed list, search, image thumbnails, keyboard map, click-to-copy via the owner, delete, pin/unpin, single latch, error channel, degraded banner | 20 mouse-free copy round-trips including one image; one window under double-toggle; 99/100 focus over the stage | Session capture, transport log |
| **M4** | Tray and settings: menu actions, Clear History confirmation, Settings opens the TOML file, launch-at-startup tray action, pause, backup, permissions, idle measurement, daily use | Tray actions work; seven days of unmodified daily use; idle metrics within G8 | `ps`/CPU delta, backup drill, journal |
| **M5** | Polish after a week: HTML/RTF fidelity if needed, multi-type replay, thumbnail cache bounds, icon states | No new blocking defect; fidelity decision recorded | Fidelity samples, cache bound test |

Gates are ordered by risk. If M-1 selects an existing manager, stop. If M0.2 shows neither focus mechanism works, renegotiate scope; the remaining option is a GNOME Shell extension, which is a different project. If M0.3 shows GTK and Slint cannot coexist, fall back to the daemon plus ephemeral popup before building product UI. If M1 finds no data-control protocol, capture also requires a Shell extension; stop and renegotiate.

### 5.5 Next step

The owner must confirm the resource defaults (O4), then run M-1 and M0.0–M0.3. No product code should be written before M0.2 and M0.3 pass, because those two stages decide whether the chosen single-process design can open a focused window and run a tray at all.

---

## Appendix — Glossary

* **Wayland** — the display protocol GNOME uses. Clients do not own screen, focus, or input; there are no global hotkeys or global cursor positions.
* **GNOME Shell / mutter** — the desktop shell and its compositor. Version 50.1 here.
* **Compositor** — the component that draws windows and owns focus and input.
* **Selection** — the current clipboard contents. "The selection changes" means the user copied something.
* **XWayland** — an X11 compatibility server inside a Wayland session; `DISPLAY=:0` points at it.
* **data-control (`wlr-data-control`, `ext-data-control`)** — optional Wayland protocols that let a background client read the clipboard without being focused. Everything about capture depends on whether mutter exposes one.
* **`wl-clipboard`** — the OS package containing the `wl-copy` and `wl-paste` binaries.
* **`wl-paste --watch <cmd>`** — re-runs `<cmd>` for each new selection, with the selected representation on stdin.
* **`wl-clipboard-rs`** — a Rust crate implementing the data-control protocols directly; no OS package.
* **`clipboard-rs`** — a cross-platform Rust crate; on Linux it is X11-only and reaches this desktop through XWayland.
* **MIME type** — a label for the content format; one selection may advertise several.
* **xdg-activation / activation token** — the Wayland mechanism that licenses a window to take focus. It may arrive as `XDG_ACTIVATION_TOKEN`.
* **D-Bus** — the desktop inter-process message bus.
* **Unix socket** — a local message channel; here the process socket in `$XDG_RUNTIME_DIR`.
* **Daemon / resident process** — a background program with a tray icon and possibly a hidden window. If it stops, capture stops and the current clipboard is lost.
* **Content hash** — a fingerprint of bytes; equal content maps to one row.
* **Dedupe** — recognizing repeated content and updating its recency instead of inserting a second row.
* **Eviction** — deleting the oldest eligible items to stay under a limit.
* **Pinned** — marked never to expire.
* **Slint** — the declarative Rust GUI toolkit used for the popup.
* **winit / femtovg / software renderer** — windowing backend / GPU renderer / CPU renderer.
* **GTK / AppIndicator / StatusNotifierItem** — the toolkit and tray protocols behind `tray-icon` on Linux; GNOME needs an extension to host the icon.
* **XDG paths** — `$XDG_CONFIG_HOME`, `$XDG_DATA_HOME`, `$XDG_STATE_HOME`, `$XDG_RUNTIME_DIR`; where config, data, logs, and sockets live.
* **XDG autostart / systemd user unit** — two ways to start a program at login. Only the unit restarts a crash.
* **WAL** — SQLite write-ahead logging; a live database file is not a consistent snapshot.
* **`VACUUM INTO`** — a SQLite command that writes a consistent copy of a live database.
* **FTS5** — SQLite's full-text search extension.
* **IME** — input method editor, used for CJK composition.
