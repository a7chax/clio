# Flatpak packaging

## Local build

Requires `flatpak` and `flatpak-builder`, the `org.freedesktop.Sdk//26.08` runtime,
and the Rust SDK extension. The manifest vendors crate sources through
`cargo-sources.json`, so the build is offline after the sources download.

With `flatpak-builder` installed:

```sh
flatpak-builder --user --install --force-clean build-dir \
  flatpak/io.github.a7chax.clio.json
flatpak run io.github.a7chax.clio
```

With the Flathub Builder app instead of the host binary:

```sh
flatpak run org.flatpak.Builder --user --install --force-clean \
  --repo=repo build-dir flatpak/io.github.a7chax.clio.json
```

The app runs `clio daemon` in the foreground, so the sandbox stays alive as long
as the tray process does.

## Permissions

- `--socket=x11` and `--share=ipc`: required for the XWayland clipboard bridge.
- `--talk-name=org.kde.StatusNotifierWatcher`: the tray icon and menu.
  Inside the sandbox `tray-icon` registers under the app's unique D-Bus name,
  so no broad `--own-name` permission is needed.
- No home filesystem access. History lives under
  `~/.var/app/io.github.a7chax.clio/data/clio`.

## Known Flatpak gaps

- **Autostart.** The tray's launch-at-startup item cannot write the host's
  autostart directory from inside the sandbox. The Flatpak build reports an
  error for that action. Add the app manually in your desktop's Startup
  Applications, using `flatpak run io.github.a7chax.clio`, or use the
  Background portal in a later version.
- **Settings.** The tray's Settings item opens the config file with `xdg-open`.
  Depending on the portal setup, the sandbox path may not open on the host.
  The file is at
  `~/.var/app/io.github.a7chax.clio/config/clio/config.toml`.
- **Screenshots.** Flathub requires at least one real screenshot in the
  metainfo before submission. Add `screenshots/tray-menu.png` or a hosted URL,
  then add a `<screenshots>` block to the metainfo.
- **Autostart portal.** Not implemented yet.

## Regenerating cargo sources

The source list was generated from `Cargo.lock` with the Flathub tool:

```sh
uv run flatpak-cargo-generator.py Cargo.lock -o flatpak/cargo-sources.json
```

The manifest embeds that list inline. Regenerate both after changing dependencies.

## Flathub submission status: blocked

Do not submit this app yet. Flathub does not accept tray-only applications,
requires meaningful development history, requires a real screenshot, and
prohibits AI-generated manifests and AI-opened submission PRs. See
[`flathub/SUBMISSION.md`](flathub/SUBMISSION.md).

## Flathub submission

1. Push a tagged release.
2. Add a screenshot and pass `appstreamcli validate`.
3. Open the new app submission issue at
   https://github.com/flathub/flathub/issues/new?template=new-app-submission.yml
4. Point reviewers at `flatpak/io.github.a7chax.clio.json`; they will create the
   `flathub/io.github.a7chax.clio` repository and move the manifest there.
