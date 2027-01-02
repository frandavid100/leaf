# Beta.5: RTF, ODT and older Word files keep more, with less memory

Published and verified; this maintenance release claims no issue closures. See [published identity and validation](LATEST_RELEASE.md).

## Contents

| PR | Change |
| --- | --- |
| [#460](https://github.com/frandavid100/leaf/pull/460) | RTF keeps everything but equations; ODT of other programs keep indexes, form fields and deletions |
| [#438](https://github.com/frandavid100/leaf/pull/438) | Word's citations, sources and bibliography |
| [#457](https://github.com/frandavid100/leaf/pull/457) | A failed save never empties a picture on a server; links and groups of files stay |
| [#444](https://github.com/frandavid100/leaf/pull/444), [#451](https://github.com/frandavid100/leaf/pull/451), [#453](https://github.com/frandavid100/leaf/pull/453), [#455](https://github.com/frandavid100/leaf/pull/455), [#459](https://github.com/frandavid100/leaf/pull/459) | `.doc` files: styles, embedded files, controls, shadows, drawings and WordArt |
| [#439](https://github.com/frandavid100/leaf/pull/439), [#461](https://github.com/frandavid100/leaf/pull/461) | Crashes inside GTK and when dragging tabs; sections move with Alt+Up and Alt+Down |
| [#454](https://github.com/frandavid100/leaf/pull/454), [#462](https://github.com/frandavid100/leaf/pull/462) | Less memory, and large files open sooner |
| [#445](https://github.com/frandavid100/leaf/pull/445), [#456](https://github.com/frandavid100/leaf/pull/456), [#463](https://github.com/frandavid100/leaf/pull/463) | What a screen reader is told, on Linux, Windows and Mac |

The engine changes are in [UPDATING_WORDCRAFT.md](../UPDATING_WORDCRAFT.md), and what each change does in
[PROJECT_STATUS.md](../PROJECT_STATUS.md).

## What beta.4 still lost without a notice

Citations with several sources and the sources' fields that Leaf doesn't show, in DOCX; the character styles of
`.doc` files (2,630 of the 5,000 real ones) and some of their WordArt titles (5). In RTF files most of the
formatting was lost, with a notice: of 1,125 real files, 26 still lose something instead of 997.

## Memory

Before publishing, the memory with the same documents is measured against beta.4. The result is added here
after publishing.

## Limits

- Some complex documents have a page more or less than in Word, and 3D charts are drawn flat.
- Equations of RTF files are lost, with a notice.
- On Windows and Mac, each system was asked for Leaf's controls and text, as a screen reader does. What is said
  aloud there, and the use with NVDA, Narrator or VoiceOver, was not checked.
- Nothing was tried in Microsoft Word, on a personal Mac or Windows computer, or with a graphics card.
- The Windows, Mac, ARM, Ubuntu and AppImage packages are built and tested after publishing.
