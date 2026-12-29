# Leaf for Mac — experimental

[Download 0.1.0-alpha.49-macos.1](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.49-macos.1),
published on 29 December 2026. It has the same source as the Linux alpha.49. Mac releases
are occasional, so a newer Linux version may exist.

You need a Mac with an Apple chip (M1 or later) and macOS 15 or later. It does not run
on Macs with an Intel processor.

## Install

1. Download the file ending in `.dmg` (about 50 MB) and open it.
2. Copy Leaf to your Applications folder and open it.
3. Apple has not notarized Leaf, so macOS may block it. If you trust this download, open
   **System Settings → Privacy & Security** and choose **Open Anyway** for Leaf.

The release also has a ZIP with the same app. Nothing else needs to be installed.
New versions do not arrive by themselves: download them from the
[releases page](https://github.com/frandavid100/leaf/releases).

## Limits

This version has only passed automatic checks: the build, its tests, that the app starts
from the command line, and the package's contents. We have no report of anyone using it
on a Mac. File dialogs, fonts, the clipboard and printing are unverified.

Work on copies of your documents, and
[tell us what goes wrong](https://github.com/frandavid100/leaf/issues/new/choose).

The package is made by the [macOS workflow](../.github/workflows/macos.yml) and
[package_macos.py](../tools/package_macos.py).
