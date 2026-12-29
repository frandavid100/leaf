# Alpha.49: new menus and documents kept as Word made them

Not published. David has to test this candidate and approve it. It is the last alpha with new
functions: only fixes follow until the beta.

## Contents

| PR | Change |
| --- | --- |
| [#329](https://github.com/frandavid100/leaf/pull/329) | Shorter menus and preferences; paper and language of new documents by region |
| [#331](https://github.com/frandavid100/leaf/pull/331) | Real Word documents: saving, fonts, drawings, forms, tables and .doc files |
| [#335](https://github.com/frandavid100/leaf/pull/335) | ODT without losses, and a notice of what others will not show |
| [#336](https://github.com/frandavid100/leaf/pull/336) | GNOME's design (items 101 to 145), one menu for each element and three places for every tool |
| [#338](https://github.com/frandavid100/leaf/pull/338) | Tab in lists with a style |
| [#340](https://github.com/frandavid100/leaf/pull/340) | Package for ARM, and Mac builds without publishing |
| [#342](https://github.com/frandavid100/leaf/pull/342) | Long editing sessions: undo and speed of Replace All, short drop caps |
| [#343](https://github.com/frandavid100/leaf/pull/343) | Missing characters are reported on macOS too |
| [#344](https://github.com/frandavid100/leaf/pull/344) | Markdown and RTF files are saved in place |
| [#346](https://github.com/frandavid100/leaf/pull/346) | Windows checks; nothing changes in Leaf |
| [#347](https://github.com/frandavid100/leaf/pull/347) | Indexes of older Word files, and no empty pages before an object that fills the page |

[Current state](../PROJECT_STATUS.md) describes each change with its tests, and
[current decisions](DECISIONS.md) why the menus are as they are. No issue is closed: the ARM
package of #334 is built after publishing.

## Limits

- Other applications do not show everything that Leaf keeps in an ODT file. Leaf says so.
- RTF files leave out headers, footers, equations, text boxes and some indents and spacing.
  Markdown keeps only simple formatting. Leaf asks before leaving anything out.
- Faults left with real documents: [real documents](REAL_DOCUMENTS.md) and
  [long sessions](LONG_SESSIONS.md).
- The Windows and Mac packages are experimental and are published separately.

## Pending

- David's approval to publish. He approved the menus on 29/12 with a trial build.
- Trying the package on Windows, macOS and ARM: each is built separately.
- Nothing was tried in Microsoft Word.
