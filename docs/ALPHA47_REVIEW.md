# Alpha.47: joining tables, linked pictures and everyday tools

Published and verified: #277 is completed. See [published identity and validation](LATEST_RELEASE.md).

## Contents

Each pull request records its own checks and limits.

| PR | Change | Issues |
| --- | --- | --- |
| [#317](https://github.com/frandavid100/leaf/pull/317) | Tables whose cells are a rounding error off their column can be joined | #277, reopened after alpha.46 |
| [#318](https://github.com/frandavid100/leaf/pull/318) | Recent documents, word count, word and paragraph shortcuts, window title and size; pictures linked to an outside file survive saving as DOCX | None |
| [#319](https://github.com/frandavid100/leaf/pull/319) | The Ubuntu workflow can add its deb to a release; does not change the application | None |

## What alpha.46 left wrong

- Its notes say that two consecutive tables can be joined, and #277 was closed with it. David
  found the command disabled: the file had 4536 twips in the column and 4535 in the cell, and
  the engine allowed a fifth of a twip. #277 was reopened and closes with this version.
- Saving a DOCX removed pictures that are only linked. Alpha.45 did it too.

## Candidates that failed

Neither was handed over or published. The failures were in the checks of the installed
package, not in the application.

- [Run 52213980518](https://github.com/frandavid100/leaf/actions/runs/52213980518): the theme
  check looked for a window titled only "Leaf". The window now names its document, so it
  clicked on the main menu's window instead.
- [Run 52224833582](https://github.com/frandavid100/leaf/actions/runs/52224833582): the font
  server answered 503 once; on the repeat, the print check expected the dialog title in
  Spanish, which now follows the language of the application. The font check now tries a
  failed download up to three times.
- [Run 52238785381](https://github.com/frandavid100/leaf/actions/runs/52238785381): stopped
  before building, because the translation template still had the previous source lines.

## David's test

On 28/12/2026 David tried the candidate with six short tests. Recent documents, joining two
tables, the linked picture, the word count and the window and tabs worked. In the keys test he
noted that the word is removed but its space stays. It did not hold up the release; it is left
for the next version.

Nothing was tried in Microsoft Word.
