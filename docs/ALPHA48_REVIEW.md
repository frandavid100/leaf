# Alpha.48: fifty everyday improvements

Published and verified; this maintenance release claims no issue closures. See [published identity and validation](LATEST_RELEASE.md).

## Contents

| PR | Change | Issues |
| --- | --- | --- |
| [#326](https://github.com/frandavid100/leaf/pull/326) | The fifty improvements David approved on 28/12, and the space left when deleting a word | None |

[Current state](../PROJECT_STATUS.md) describes each block with its tests.

## David's test of the third candidate

David tested [run 52318121324](https://github.com/frandavid100/leaf/actions/runs/52318121324)
on 28/12: fifteen of the nineteen checks passed. That candidate is not to be published. The
fourth candidate changes what failed:

| Check | What happened | Now |
| --- | --- | --- |
| 4 | Only DOCX and ODT were offered. The cause was not reproduced: Export worked, but its format depended on typing the ending, and Save As refused the others. | Export asks for the format first. Save As also writes a copy when the name ends in .rtf, .md, .html or .txt. |
| 7 | Tab before an item typed tabs when a Word style gives the list. | The item takes the style of the next level, or moves with its bullet when the list has only one. |
| 17 | One edit was listed as several changes, because the file keeps one per second of typing. | Text by one author that runs on is one change, and typing over text is one replacement. |
| 19 | Shift+F3 changed the case of the match instead of going back. | It goes back while the match that was found is still selected. |

`tools/retest48-key-test.sh` repeats the four with the keyboard, in the native build and, with
the desktop portal's file chooser, in the installed Flatpak.

## Limits

- RTF, Markdown, HTML and plain text are written as copies. Saving stays in DOCX and ODT.
- Documents with a password keep no recovery copies, cannot be compared and cannot be saved as
  templates. A forgotten password cannot be recovered.
- F4 does not repeat typing nor table changes. Rotated shapes show an unrotated frame.
- The installed Flatpak refuses to rename files given one by one. Dropped files and the
  Templates folder depend on its permissions.

## Candidates that failed

[Run 52284651872](https://github.com/frandavid100/leaf/actions/runs/52284651872) stopped before
packaging and was not handed over. The failure was in a check, not in the application: it
compared the first page's thumbnail without its border with a template's page with it. Two
templates written at once have no fixed order, and with the other one first the difference
went from two pixels to three.

[Run 52299914419](https://github.com/frandavid100/leaf/actions/runs/52299914419) passed the
native tests and stopped in the installed package, also in a check. The toolbar test hides the
sidebar on purpose, new tabs now remember it, and it later expected the Start panel to be
visible. The older GTK of the native tests did not notice. Before the third candidate, the
remaining installed checks were run here against GTK 4.20, the one in GNOME 49.

## David's test of the fourth candidate

On 29/12 David repeated the four checks and approved publishing it. Exporting, the changes and
Shift+F3 worked. In the list, the bullet and the text moved together but also down a little. He
chose to publish and leave that for the next version.

Except for those four, the tests of the new features run against the native build, not the
installed Flatpak. Nothing was tried in Microsoft Word.
