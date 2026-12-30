# Beta.1: only fixes, and documents closer to Word

Published and verified; this maintenance release claims no issue closures. See [published identity and validation](LATEST_RELEASE.md).

## Contents

| PR | Change |
| --- | --- |
| [#349](https://github.com/frandavid100/leaf/pull/349) | Tables nearer to Word's, British spelling, and exports that keep the old file on a full disk |
| [#358](https://github.com/frandavid100/leaf/pull/358) | The formatting of older Word files |
| [#360](https://github.com/frandavid100/leaf/pull/360), [#362](https://github.com/frandavid100/leaf/pull/362), [#363](https://github.com/frandavid100/leaf/pull/363), [#364](https://github.com/frandavid100/leaf/pull/364) | Pages that end where Word's do, and the width of the fonts that are missing |
| [#361](https://github.com/frandavid100/leaf/pull/361) | The window stays maximized when Windows maximizes it |
| [#366](https://github.com/frandavid100/leaf/pull/366) | The Flatpak of GitHub on GNOME 51 |
| [#369](https://github.com/frandavid100/leaf/pull/369), [#372](https://github.com/frandavid100/leaf/pull/372), [#373](https://github.com/frandavid100/leaf/pull/373), [#374](https://github.com/frandavid100/leaf/pull/374) | Pictures, frames, pattern fills, shapes, older drawings and charts |
| [#371](https://github.com/frandavid100/leaf/pull/371) | The keys and the application menu of a Mac, and quitting from the Dock |

[Current state](../PROJECT_STATUS.md) describes each change with its tests. There are no new functions since alpha.49.

## The version

`0.1.0-beta.1` comes after every alpha in AppStream, Flatpak, Debian (`0.1.0~beta.1`) and the Store
(`1.0.10011.0`). The scripts and workflows that only took an alpha now take both. The Flatpak of
GitHub keeps the branch `alpha`, so that it updates the Leaf already installed instead of adding
another one beside it; the names of the workflow, its artifact and its markers stay too.

## Real documents

The 10,000 documents were opened, saved and reopened on 30/12/2026 with #374, the last change to the
engine, the readers or the writers. After it only the Mac's keys and the version change, and the audit
does not run that code, so it is not repeated: [results](REAL_DOCUMENTS.md).

## Limits

- Some complex documents have a page more or less than in Word, and 3D charts are drawn flat.
- Other applications do not show everything that Leaf keeps in an ODT file. Leaf says so.
- Nothing was tried in Microsoft Word.
- The Windows, Mac, ARM, Ubuntu and AppImage packages are built and tested after publishing.
