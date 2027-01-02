# Leaf for Windows — experimental

[Download 0.1.0-beta.5-windows.1](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-beta.5-windows.1), published and verified on 2 January 2027. Windows 10/11 x86_64 is the target;
automated checks ran on Windows Server 2022 x64. The installer is about 40 MB and
the ZIP about 60 MB. This is based on Linux beta.5 and is an occasional release.

## Use

The setup executable installs for the current user without administrator access.
The ZIP includes the same runtime: extract it and open `bin/leaf.exe`. No separate
GTK, Rust, GNOME, MSYS2 or Linux installation is required. Both preserve Leaf's
existing interface. The installer adds a Start menu entry and an optional desktop
shortcut; it does not take over default document associations.

Preferences and imported dictionaries are stored in `%APPDATA%/Leaf`, and recovery
in `%LOCALAPPDATA%/Leaf/recovery`. The ZIP also uses these folders; it is a portable
application package, not a self-contained user profile. Removing the installation
preserves these user files. Set your full author name in Preferences. The default
template folder is `%APPDATA%/Microsoft/Windows/Templates` when it exists; choose
another folder through Preferences when needed.

## Build and release

[Windows workflow](../.github/workflows/windows.yml) installs GTK/libadwaita from
MSYS2 UCRT64 and uses Rust's GNU Windows target. WordCraft and Cargo.lock remain
pinned. The optimized binary is assembled by
[package_windows.py](../tools/package_windows.py) with transitive native DLLs,
icons, gettext catalogs, schemas, dictionaries, runtime licenses and a package
manifest. [Inno Setup definition](../packaging/windows/leaf.iss) wraps those same
files in a per-user installer.

[test_windows.ps1](../tools/test_windows.ps1) tests a ZIP extracted under a Unicode
path with spaces, removes developer tools from PATH and checks real GTK windows
in English/Spanish. The package diagnostic decodes its SVG icon, finds its bundled
dictionaries, saves/reopens/overwrites DOCX and ODT in Unicode paths, exports PDF
and persists preferences. The workflow tests installation, the installed program
and removal. A separate Linux job checks formatting, catalogs, Python/Rust tests,
optimized GUI compilation and localized windows before publication.

The [promotion workflow](../.github/workflows/publish-windows.yml) also accepts a
successful candidate run ID. It verifies source ancestry and candidate digests,
adds current notices, retains the executable unchanged, rechecks both final
packages and publishes those exact bytes. Increment `packaging/windows/sequence.txt`
for a second Windows package of the same Linux version.

Use **Actions → Leaf — experimental Windows package → Run workflow** when a new
Windows build is wanted. Enable `publish` to release its verified artifacts. Ordinary
Linux releases do not trigger Windows builds. During setup, changes to this Windows
packaging workflow also run its checks; `[windows-release]` on such a main commit
explicitly enables publication after those checks. Artifacts include source/run
identity and SHA-256 sums. Releases use a separate `-windows.N` tag and do not move
Linux tags. Signing is not configured.

## Limits

Automated success is not human validation on a personal Windows computer.
Physical printing and GPU-specific behavior are unverified. Screen readers can use the
window and read the text of the page, because `packaging/gtk-accesskit.sh` builds GTK with
AccessKit; a check asks Windows for both, but no person has tried it with a screen reader.
The packaged checks use GTK's Cairo renderer. File chooser, clipboard transfers
with third-party apps and real printer drivers still need interactive testing.
Use copies of important documents; the existing DOCX/ODT preservation limits apply.
An unsigned build may show a Windows reputation warning. Runtime package versions
are recorded in BUILD.json, with licenses and source links in the package.

## Latest verified release

It uses the same application source as the Linux beta.5 package.

- Executable source: `a82bae974eea55dee62e0bc53e6f262adeb6045f`, the tag of the Linux beta.5.
- [Build and 476 Windows/479 Linux Rust tests](https://github.com/frandavid100/leaf/actions/runs/53127161109),
  [portable/installed checks and publication](https://github.com/frandavid100/leaf/actions/runs/53133098710).
- Installer: 41,152,954 bytes; SHA-256 `3f66610ec56a9c4f7dc279fab9e667fb833e4a007bc4e26637f89f67f3d4d37a`.
- Portable ZIP: 63,254,054 bytes; SHA-256 `a8e7977ad632b13bb7bd0feed2411ffac5c896c645660459996bd2a6bd99b321`.

The sizes and checksums are GitHub's; `BUILD.txt`
identifies the source and successful workflow above.
These are automated checks, not a report of personal Windows testing.

## Verified first release

- Executable source/tag: `3f16eac843e91a9a725ddf27ff91faaa32ce5b4d`.
- [Build, 210 Windows/211 Linux tests, portable and installed checks](https://github.com/frandavid100/leaf/actions/runs/42496853724).
- [Final package checks and publication](https://github.com/frandavid100/leaf/actions/runs/42499295215), packaging source `54114e38f9134e6d8c6a08b40913ace4b35eaa0e`.
- 63 native DLLs; no separately installed GTK/MSYS2 was used by the relocated or installed checks.
- Final installer SHA-256: `6377a35c58b6104aff1279b5157e222bef303b85aa4259e0007a6ab66b8a2422`.
- Final ZIP SHA-256: `375b60ef91291b68355a4009f7adc0668d07a1a732eea0b9e948bbd7096867c5`.

The public release is a prerelease and does not replace the latest Linux release.
Its four assets, digests and source tag were confirmed through GitHub's API.
