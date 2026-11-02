# Flatpak packaging

| File | Purpose |
| --- | --- |
| `io.github.pengtor.Lattice.json` | Release manifest, builds a pinned git commit |
| `io.github.pengtor.Lattice.Devel.json` | Development manifest, builds the working tree |
| `cargo-sources.json` | Generated offline crate sources for `Cargo.lock` |
| `io.github.pengtor.Lattice.desktop` | Desktop entry |
| `io.github.pengtor.Lattice.metainfo.xml` | AppStream metadata |
| `io.github.pengtor.Lattice.svg` | Application icon |
| `build.sh` | Builds and installs for the current user |

## Build and run

```sh
./flatpak/build.sh              # working tree
./flatpak/build.sh --release    # pinned release commit
flatpak run io.github.pengtor.Lattice
```

The manifests target `org.freedesktop.Platform`/`org.freedesktop.Sdk` 26.08 and
the matching `org.freedesktop.Sdk.Extension.rust-stable`. `build.sh` passes
`--install-deps-from=flathub`, so the first build downloads them. If the Rust
extension is not available locally yet:

```sh
flatpak install flathub org.freedesktop.Sdk.Extension.rust-stable//26.08
```

`build.sh` installs with `--user`, so it needs no root. `flatpak-builder` shells
out to `appstreamcli` when exporting; on NixOS none of `flatpak`,
`flatpak-builder` or `appstreamcli` is on `PATH` by default, so the script
re-executes itself through `nix-shell -p flatpak flatpak-builder appstream`.
That keeps `./flatpak/build.sh` working on a stock NixOS host without adding the
build tools to `environment.systemPackages`.

On NixOS, enable the system side once (in `configuration.nix` or the flake's
module) so that `flatpak run` finds the user installation and apps show up in
desktop menus:

```nix
services.flatpak.enable = true;
```

Then `sudo nixos-rebuild switch`. Until that is done, a user-only install has to
be launched with `flatpak run --user io.github.pengtor.Lattice`: `flatpak run`
otherwise fails while opening the nonexistent `/var/lib/flatpak/repo`.

## Updating the release manifest

The release manifest pins the source to a commit, which is what a Flathub
submission needs. After committing a release, replace `commit` in
`io.github.pengtor.Lattice.json` with the new hash:

```sh
git rev-parse HEAD
```

Using a signed tag instead is fine too (`"tag": "v0.1.3"`); flatpak-builder
accepts `tag`, `commit`, or `branch`.

## Regenerating cargo-sources.json

Every crate in `Cargo.lock` is vendored so the build needs no network. After
changing dependencies, regenerate the file:

```sh
curl -LO https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/master/cargo/flatpak-cargo-generator.py
uv run flatpak-cargo-generator.py Cargo.lock -o flatpak/cargo-sources.json
```

`uv` reads the script's inline PEP 723 dependencies. Without `uv`, use a Python
environment with `aiohttp` and `tomlkit` installed. Delete the downloaded
generator afterwards; only `cargo-sources.json` belongs in the repository.

## Sandbox notes

* **Workbooks and settings.** The app deliberately has no file picker: it reads
  and writes `<name>.json` and `lattice-settings.json` in its working directory.
  The manifest therefore grants `--filesystem=home`; a desktop launch starts in
  the home directory, and a terminal launch starts in the directory it was
  invoked from (when that is reachable). If a file picker is added later, this
  can be narrowed to the document portal.
* **GPU.** `wgpu` needs a DRM device, hence `--device=dri`. The freedesktop
  runtime ships Mesa, including the software Vulkan driver, so this also works
  on machines without a GPU driver.
* **Window identity.** `examples/spreadsheet/src/lib.rs` sets the winit
  application id to `io.github.pengtor.Lattice`, matching the desktop file (and
  the `StartupWMClass` entry). Without it the window has an empty `WM_CLASS`
  and desktop shells cannot associate it with the exported icon.
* **Theme changes.** The `linux-theme-detection` feature asks the desktop
  portal for the color scheme, which works inside the sandbox.

## Flathub

For a Flathub submission, copy `io.github.pengtor.Lattice.json` and
`cargo-sources.json` into a `flathub/io.github.pengtor.Lattice` repository,
keep the source pinned to a commit or tag, and run the linter:

```sh
flatpak run --command=flatpak-builder-lint org.flatpak.Builder manifest io.github.pengtor.Lattice.json
```
