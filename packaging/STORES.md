# Getting Sorbi into the app stores

Sorbi has the same id everywhere on Linux: `io.github.zeyckler.Sorbi` (Flatpak) and `sorbi` (Snap). The steps
marked **once** are for the project's owner, with their own accounts.

## Snap Store (Ubuntu's App Center, Discover on Kubuntu)

`snap/snapcraft.yaml` builds Sorbi from source on `core24`, strictly confined. The GNOME
extension brings graphics, X11 and Wayland, the desktop portal (for the light or dark look) and
notifications; `unity7` lets it show its tray icon (ksni uses `/StatusNotifierItem` and
`/MenuBar`, the paths it allows) and `home` lets it read the buddy packs you drag in. Inside the snap
its data lives in `~/snap/sorbi/current/.local/share/sorbi`.

The release workflow builds the snap for amd64 and arm64 on every `v*` tag and attaches both to
the GitHub release. To publish them too:

1. **Once**: make an account at <https://snapcraft.io> and install the tool:
   `sudo snap install snapcraft --classic`.
2. **Once**: `snapcraft login`, then reserve the name: `snapcraft register sorbi`.
3. **Once**: make credentials for the workflow and save the output as the repository secret
   `SNAPCRAFT_STORE_CREDENTIALS` (Settings, Secrets and variables, Actions):
   `snapcraft export-login --snaps=sorbi --acls package_access,package_push,package_update,package_release -`
4. **Once**: on <https://snapcraft.io/sorbi/listing> add the screenshots (`docs/*.png`), pick the
   categories (Utilities, Health and fitness) and publish the listing.
5. Push a tag: the workflow uploads both snaps and releases them to the `stable` channel.

To try a build on your computer: `snapcraft` (it needs LXD or Multipass), then
`sudo snap install --dangerous ./sorbi_*.snap`.

## Flathub (Discover, GNOME Software and most distributions)

`packaging/linux/flathub/io.github.zeyckler.Sorbi.yml` builds Sorbi on Flathub from the source of a release tag,
offline: `cargo-sources.json`, next to it, lists every crate in `Cargo.lock` for flatpak-builder to
download; make it again whenever `Cargo.lock` changes:
`python3 packaging/linux/flathub/cargo-sources.py Cargo.lock > packaging/linux/flathub/cargo-sources.json`.
The store page comes from `packaging/linux/flatpak/sorbi.metainfo.xml`: add a `<release>` to it
before each tag (`packaging/version.sh` checks).

1. Tag the release and push it to GitHub (the screenshots in the AppStream file are read from
   there, so the repository has to be public first).
2. In the manifest, set `tag` to the release's tag and add its `commit` (`git rev-parse v0.1.0`).
3. Try it from `packaging/linux/flathub/`:
   `flatpak-builder --user --install --install-deps-from=flathub --force-clean build-dir io.github.zeyckler.Sorbi.yml`,
   then `flatpak run io.github.zeyckler.Sorbi`. Flathub's linter should pass too:
   `flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest io.github.zeyckler.Sorbi.yml`.
4. **Once**: fork <https://github.com/flathub/flathub>, make a branch from `new-pr`, add the
   manifest and `cargo-sources.json` at its root, and open a pull request against `new-pr`
   titled "Add io.github.zeyckler.Sorbi". Reviewers may ask why it uses X11 and reads your home folder: the
   comments in the manifest explain both.
5. Once it is merged, Flathub makes the repository `flathub/io.github.zeyckler.Sorbi`: each new release is a
   pull request there with the new `tag`, `commit` and `cargo-sources.json`.
6. **Once**: log in to <https://flathub.org> with GitHub and verify the app (the check mark next
   to its name), which works because the id matches `github.com/Zeyckler`.

## WinGet (Windows)

Sorbi is packaged for WinGet under the identifier `Zeyckler.Sorbi` in
<https://github.com/microsoft/winget-pkgs>, pointing to the universal x64/ARM64 Inno Setup
installer attached to each GitHub release.

1. **Once**: wait for the initial package pull request in `microsoft/winget-pkgs` to be merged
   (and sign the Microsoft CLA if requested on the PR).
2. **Once**: create a GitHub Classic Personal Access Token with the `public_repo` scope and save
   it as the repository secret `WINGET_TOKEN` (Settings, Secrets and variables, Actions).
3. Push a `v*` tag: the release workflow runs `vedantmgoyal9/winget-releaser@v2` after uploading
   the release assets and opens an update pull request in `microsoft/winget-pkgs` via the
   `Zeyckler/winget-pkgs` fork.
