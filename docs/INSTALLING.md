# Install and update Leaf

Leaf is available for Linux as an experimental x86_64 Flatpak through
[FlatPark](https://flatpark.org/apps/io.github.frandavid100.leaf/) or as a standalone
bundle on [GitHub Releases](https://github.com/frandavid100/leaf/releases).
It is not currently published on Flathub. Use copies of important documents while
testing the alpha. For the experimental Windows installer and portable ZIP, see
[Windows installation and limitations](WINDOWS.md). For the experimental Mac package, see
[Mac installation and limitations](MACOS.md).

## Experimental Ubuntu deb

For Ubuntu 26.10 amd64, an optional native deb package is available with alpha.49.
See [Ubuntu installation and validation](UBUNTU.md).

## Experimental AppImage

An [AppImage of alpha.49](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.49-appimage.1) is available for x86_64. It includes GTK and libadwaita
and needs glibc 2.39 or newer (Ubuntu 24.04, Fedora 40, Debian 13 or newer) and FUSE.
Make the file executable and open it:

```sh
chmod +x Leaf-0.1.0-alpha.49-x86_64.AppImage
./Leaf-0.1.0-alpha.49-x86_64.AppImage
```

If it reports a FUSE problem, install your distribution's FUSE package or add
`--appimage-extract-and-run`. The AppImage runs without a sandbox, does not add itself
to your launcher and has no automatic updates. AppImages are not built for every alpha.

## Install from FlatPark

Download [Leaf's installation file](https://dl.flatpark.org/io.github.frandavid100.leaf.flatpakref) and open it with
your software manager. It adds the FlatPark remote and installs Leaf. Or do it from a terminal:

```sh
flatpak remote-add --user --if-not-exists flatpark https://dl.flatpark.org/flatpark.flatpakrepo
flatpak install --user flatpark io.github.frandavid100.leaf
```

FlatPark provides new alphas through the normal Flatpak update mechanism. Update
with your software manager or `flatpak update --user`. Whether updates are applied
automatically depends on your software manager's settings. FlatPark uses the
GNOME 51 runtime; it maintains its own package around Leaf's upstream release.

The instructions below apply to the separate GitHub bundle.

## Install a GitHub bundle with GNOME Software

Download the file ending in `-x86_64.flatpak` from the release you want to try, or in `-aarch64.flatpak` for a computer with an ARM processor (from alpha.49, not yet tried on a real one). Open it with GNOME Software and choose Install. Check the release's included `INSTALL.md` for instructions specific to that version.

The bundle needs the GNOME 49 runtime from Flathub. If it is missing, the runtime is downloaded separately; the total first-install download can be considerably larger than the Leaf bundle.

## Install a GitHub bundle from a terminal

Open a terminal in the folder containing the downloaded bundle. Add the runtime source if needed:

```sh
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
```

Install the bundle by passing its actual filename to `flatpak install --user`. You can drag the downloaded file into the terminal to insert its path. Then launch Leaf from your application menu or run:

```sh
flatpak run io.github.frandavid100.leaf
```

The app uses the same application ID across alpha releases. To update, install a newer bundle over the current version. Do not uninstall or remove app data to update. These bundles do not include an automatic Leaf update feed.

## Files and preferences

Open documents through the native file selector or your file manager's Open With action. Leaf does not change your default editor automatically. Preferences and recovery data are stored under `~/.var/app/io.github.frandavid100.leaf`.

English and Spanish interfaces follow the system language. The document view follows the light or dark appearance setting. [Testing guide](TESTING.md) · [Report a problem](https://github.com/frandavid100/leaf/issues/new/choose).
