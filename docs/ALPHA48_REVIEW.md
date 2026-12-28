# Alpha.48: fifty everyday improvements

Not published. David has to test this candidate and approve it.

## Contents

| PR | Change | Issues |
| --- | --- | --- |
| [#326](https://github.com/frandavid100/leaf/pull/326) | The fifty improvements David approved on 28/12, and the space left when deleting a word | None |

[Current state](../PROJECT_STATUS.md) describes each block with its tests.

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

## Pending

- David's test. Passwords, opening and saving, and deleting with the keyboard matter most,
  because they can affect his documents.
- The tests of the new features run against the native build, not the installed Flatpak.
- Nothing was tried in Microsoft Word.
