# Flathub submission manifest

This copy builds from the upstream tag instead of the local directory, which is
what Flathub requires.

- App ID: `io.github.a7chax.clio`
- Source: `https://github.com/a7chax/clio.git`, tag `v0.1.2`
- Runtime: `org.freedesktop.Platform//26.08`
- SDK extension: `org.freedesktop.Sdk.Extension.rust-stable`

Test it locally:

```sh
flatpak run org.flatpak.Builder --user --install --force-clean \
  --disable-rofiles-fuse build-dir-flathub \
  flatpak/flathub/io.github.a7chax.clio.json
```

Before submitting:

1. Add at least one real screenshot to the metainfo and commit it.
2. Run `appstreamcli validate` on the metainfo.
3. Open https://github.com/flathub/flathub/issues/new?template=new-app-submission.yml
   with the app ID, repo URL, tag, and this manifest.
4. Reviewers create `flathub/io.github.a7chax.clio`; copy this manifest there.

Do not pass `--own-name` for the tray. Inside Flatpak, `tray-icon` disables its
well-known name and registers under the app's unique D-Bus name.
