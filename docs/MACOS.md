# Leaf for Mac — experimental

[Download 0.1.0-beta.2-macos.1](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-beta.2-macos.1),
published on 31 December 2026. It is the same application as the Linux beta.2. Mac releases
are occasional, so a newer Linux version may exist.

You need a Mac with an Apple chip (M1 or later) and macOS 15 or later. It does not run
on Macs with an Intel processor.

## Install

1. Download the file ending in `.dmg` (about 50 MB) and open it.
2. Copy Leaf to your Applications folder and open it.
3. Apple has not notarized Leaf, so macOS may block it. If you trust this download, open
   **System Settings → Privacy & Security** and choose **Open Anyway** for Leaf.

The release also has a ZIP with the same app. Nothing else needs to be installed.

## New versions

Up to 0.1.0-beta.2, new versions do not arrive by themselves: download the next one from the
[releases page](https://github.com/frandavid100/leaf/releases) and replace Leaf with it.

After that one, Leaf looks for new versions once a day and offers to install them. To look at any
time, choose **Check for Updates…** in the Leaf menu, at the top of the screen. Leaf has to be in
your Applications folder, not in the `.dmg`.

## Keys

Leaf uses the keys of a Mac: Command for shortcuts, and Option to move and delete by words.
**Command+/** shows the whole list. Some are not the usual ones, because macOS keeps those:
Replace is Shift+Command+H and full screen, Control+Command+F.

## Limits

Each version is built and tried on a GitHub Mac: updating an older copy, writing, formatting and saving a document with
the keyboard, opening documents as Finder does, the application menu, and quitting with unsaved
changes. File dialogs, fonts,
copying from other applications and printing are unverified.

Work on copies of your documents, and
[tell us what goes wrong](https://github.com/frandavid100/leaf/issues/new/choose).

The package is made by the [macOS workflow](../.github/workflows/macos.yml) and
[package_macos.py](../tools/package_macos.py).
