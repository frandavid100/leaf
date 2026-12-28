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

## Pending

- David's test. Passwords, opening and saving, and deleting with the keyboard matter most,
  because they can affect his documents.
- The tests of the new features run against the native build, not the installed Flatpak.
- Nothing was tried in Microsoft Word.
