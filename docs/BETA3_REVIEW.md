# Beta.3: text, comments and notes that beta.2 could lose are kept

Published and verified; this maintenance release claims no issue closures. See [published identity and validation](LATEST_RELEASE.md).

## Contents

| PR | Change |
| --- | --- |
| [#424](https://github.com/frandavid100/leaf/pull/424) | The text of boxes with pictures, and the comments and notes of `.doc` files, are kept; exact margins; more pages as in Word |
| [#421](https://github.com/frandavid100/leaf/pull/421) | Opening a `.doc` says what Leaf can't keep |
| [#394](https://github.com/frandavid100/leaf/pull/394) | A file changed by another program is never written over without asking |
| [#420](https://github.com/frandavid100/leaf/pull/420), [#426](https://github.com/frandavid100/leaf/pull/426) | No empty pages where Word leaves none; shapes, WordArt and watermarks of `.doc` files |
| [#406](https://github.com/frandavid100/leaf/pull/406), [#408](https://github.com/frandavid100/leaf/pull/408) | Shadows and soft edges fade without steps |
| [#410](https://github.com/frandavid100/leaf/pull/410), [#423](https://github.com/frandavid100/leaf/pull/423) | Less memory with unused fonts, long tables, theses and Home |
| [#397](https://github.com/frandavid100/leaf/pull/397), [#409](https://github.com/frandavid100/leaf/pull/409) | Recent documents in Home; order of the toolbar |
| [#407](https://github.com/frandavid100/leaf/pull/407) | Pasted links, and typing in the font and language choosers |
| [#399](https://github.com/frandavid100/leaf/pull/399), [#418](https://github.com/frandavid100/leaf/pull/418) | Mac: menu bar in Leaf's language, and updates from inside the app |

The engine changes are in [UPDATING_WORDCRAFT.md](../UPDATING_WORDCRAFT.md).

## What beta.2 could lose

- In DOCX, the text of a box or shape filled with a picture, and of some older boxes with a picture
  among their text. The saved file lost it too.
- In `.doc`, all the comments, and the footnotes and endnotes with a mark of their own.

Comparing the words of the 10,000 files of [REAL_DOCUMENTS](REAL_DOCUMENTS.md) with the copies that
Leaf saves finds no other loss, leaving aside garbled characters in 5 damaged files.

## Memory

Before publishing, the memory with the same documents is measured against beta.2: an average more than
5 % higher blocks the release. With the 13 documents of posy-ui's `tools/consumo`, opened three times
each without a graphics card, beta.3 takes 137 MB on average and beta.2, 189: 27 % less. No document takes more.

## Long sessions

500 of the real DOCX, with 34,376 random edits, and 50 stopped without warning while writing: no crash,
and every edited document recovered. One text is lost on reopening, that of a footnote pasted inside
another footnote ([#428](https://github.com/frandavid100/leaf/issues/428)).

## Limits

- Many tables of `.doc` files appear, and are saved, without the lines of their cells: Leaf doesn't
  read the borders that single cells carry in that format. Beta.2 did the same.
- Numbers and bullets of `.doc` files that come only from a paragraph's style aren't shown or saved (190 of 5,000
  files), and highlighter colors are wrong (367). Beta.2 did the same.
- Some complex documents have a page more or less than in Word, and 3D charts are drawn flat.
- Nothing was tried in Microsoft Word, or on a computer with a graphics card.
- The Windows, Mac, ARM, Ubuntu and AppImage packages are built and tested after publishing.
