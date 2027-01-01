# Beta.4: older Word files keep their formatting

Published and verified; this maintenance release claims no issue closures. See [published identity and validation](LATEST_RELEASE.md).

## Contents

| PR | Change |
| --- | --- |
| [#432](https://github.com/frandavid100/leaf/pull/432) | `.doc` files: cell borders, highlighting, numbers and bullets of styles, notes, form fields, cropped pictures |
| [#435](https://github.com/frandavid100/leaf/pull/435) | Page borders, text over links and shadows of boxes are kept; tables beside shaded text are seen |
| [#431](https://github.com/frandavid100/leaf/pull/431) | Larger icon |
| [#434](https://github.com/frandavid100/leaf/pull/434) | GNOME's Reduce Motion |
| [#429](https://github.com/frandavid100/leaf/pull/429) | Mac: the save question comes to the front; language and paper of the system |

The engine changes are in [UPDATING_WORDCRAFT.md](../UPDATING_WORDCRAFT.md).

## What beta.3 still lost without a notice

Of the 5,000 `.doc` files: cell borders (986), the color of yellow highlighting (367), the number of notes
(about 300), page borders (154) and the text over links (268), and the numbers and bullets of styles (190).
Of the 5,000 DOCX: the text over links (259), where page borders are measured from (about 110) and the
shadow of boxes (about 45). How they were found: [REAL_DOCUMENTS](REAL_DOCUMENTS.md).

## Memory

Before publishing, the memory with the same documents is measured against beta.3: an average more than
5 % higher blocks the release. With the 13 documents of posy-ui's `tools/consumo`, opened five times
each without a graphics card, beta.4 takes 140.5 MB on average and beta.3, 137.4: 2.2 % more. Every document
takes 2 to 6 MB more, a blank page too. The cause is being looked for with issue
[#414](https://github.com/frandavid100/leaf/issues/414).

## Real documents and long sessions

The 10,000 real documents open, save and reopen without a failure, and 1,459 of 1,542 DOCX have Word's number
of pages. 500 long sessions, with 33,392 random edits, lost no text.

## Limits

- Some complex documents have a page more or less than in Word, and 3D charts are drawn flat.
- Nothing was tried in Microsoft Word, on a personal Mac or Windows computer, or with a graphics card.
- The Windows, Mac, ARM, Ubuntu and AppImage packages are built and tested after publishing.
