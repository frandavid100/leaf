# Current state of Leaf

## 29/12/2026 — long editing sessions, for the release after alpha.48

David hardly uses word processors, so long use is simulated: real documents are opened, edited at
random, undone and redone, saved and reopened many times, and stopped without warning. How, and
what is left as it is: [long sessions](docs/LONG_SESSIONS.md). No crash in 100,000 edits, Undo
always gives back the same document, and the recovery copy too. Fixed:

- Replace All and Clean Up Text with more than 500 changes could not be undone whole, and took
  the earlier Undo steps with them.
- Replace All with thousands of matches stopped Leaf for up to 40 seconds; now about one.
- A paragraph of up to 16 letters with a drop cap was joined to the next one on opening a file.
  Patch `patches/craft-libs-0.22-short-drop-cap.patch`.

Tests: `tests/long_sessions.rs`.
