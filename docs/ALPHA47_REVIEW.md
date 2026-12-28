# Alpha.47: joining tables, linked pictures and everyday tools

Not published. David has to test this candidate and approve it.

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

## First candidate

[Run 52213980518](https://github.com/frandavid100/leaf/actions/runs/52213980518) passed the
native suite and GNOME 51 but failed one installed check: it looked for a window titled only
"Leaf". The window now names its document, so the check clicked on the main menu's window
instead. The check was corrected; the application did not change.

## Pending

- David's test. Recent documents matter most, because the installed Flatpak opens files
  through the document portal.
- Nothing was tried in Microsoft Word.
