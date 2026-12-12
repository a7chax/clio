# Flathub submission status: blocked

Do not open a submission pull request for this app in its current form.

## Policy blockers

1. **Tray-only applications are not accepted.** Flathub's inclusion policy lists
   "Applications that operate exclusively as tray applets" under impermissible
   submissions. clio has no window; the tray menu is the entire interface.
2. **Insufficient development history.** The repository and releases are new.
   Flathub requires meaningful history, real-world use, and evidence of ongoing
   maintenance. A one-day-old project generally does not qualify.
3. **AI-generated manifest is prohibited.** Flathub requires that manifests not
   contain AI-generated or AI-assisted content. This manifest was generated with
   an AI agent. The submitter must author the Flathub manifest themselves.
4. **AI agents may not open the PR.** Flathub policy prohibits AI tools or agents
   from opening or automating submission pull requests, generating their commit
   messages, descriptions, review comments, or replies.
5. **No screenshot.** Flathub requires at least one real screenshot in the
   metainfo. A tray menu is not a normal app window and would not satisfy the
   screenshot guidance without a windowed interface.
6. **Unsupported environment dependency.** Capture relies on the XWayland
   clipboard bridge because GNOME exposes no data-control protocol. The app is
   also GNOME/AppIndicator-oriented, which risks the environment-locked rule.

## Technical checks already fixed

- Manifest linter: `finish-args-portal-talk-name` was fixed by removing the
  explicit portal bus-name permission.
- `appstreamcli validate` passes on the current metainfo.
- The manifest builds and the app runs locally as a Flatpak.

## What would have to change before a human submits

1. Add a real window with search and a list so the app is not tray-only.
2. Build a development history and real usage over time.
3. Add a real, captioned screenshot of that window to the metainfo.
4. Rewrite the Flathub manifest by hand from the upstream sources. Do not reuse
   this generated file.
5. Run the Flathub linter and permission review locally.
6. Follow https://docs.flathub.org/docs/for-app-authors/submission as a human
   submitter, with the manifest at the top level of the submission branch.
