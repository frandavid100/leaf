# Alpha.46: WordCraft 0.22, speed and clarity

Published and verified: #1, #99, #152, #252, #261, #265, #267, #268, #277, #281, #284, #292, #293, #300 are completed. See [published identity and validation](LATEST_RELEASE.md).

## Third candidate

It adds these pull requests to the second candidate. Each one records its own checks
and limits.

| PR | Change | Issues |
| --- | --- | --- |
| [#302](https://github.com/frandavid100/leaf/pull/302) | Shortcuts in non-Latin layouts, toolbar font size, warning before an incomplete PDF | #300, #284, #293 |
| [#304](https://github.com/frandavid100/leaf/pull/304) | Borders on selected cells or the whole table, table cell margins | #265, #268 |
| [#309](https://github.com/frandavid100/leaf/pull/309) | Separate inside lines, margins per cell, clear and delete cells, table description | #265, #268 |
| [#305](https://github.com/frandavid100/leaf/pull/305) | No recovery offer for documents closed normally | #231, stays open until David confirms his cases |
| [#306](https://github.com/frandavid100/leaf/pull/306) | Format kept after deleting a whole paragraph, numbering design changed in place, space inside shading | #152, #261, #281 |
| [#312](https://github.com/frandavid100/leaf/pull/312) | Custom list designs remembered and reapplied | #261 |
| [#307](https://github.com/frandavid100/leaf/pull/307) | Missing-font notice only for fonts really missing, refresh of every tab | #279, stays open for the FlatPark network permission |
| [#310](https://github.com/frandavid100/leaf/pull/310) | Engine branch: unequal columns, footnotes in table rows, joining tables | #1, #99, #277 |
| [#308](https://github.com/frandavid100/leaf/pull/308) | Image transparency and borders, separate wrapping and position, size when replacing | #267 |
| [#313](https://github.com/frandavid100/leaf/pull/313) | Screen readers read alternative text in the document | #267 |
| [#311](https://github.com/frandavid100/leaf/pull/311) | Words Only with every underline | #252 |
| [#314](https://github.com/frandavid100/leaf/pull/314) | Save As when the open file is read-only | Found in David's test |
| [#315](https://github.com/frandavid100/leaf/pull/315) | ODT files keep style borders, the bullet font, footer spacing and unused styles again | Found in the second candidate |
| [#291](https://github.com/frandavid100/leaf/pull/291) | Redrawn application icons | None |
| [#283](https://github.com/frandavid100/leaf/pull/283) | Experimental Ubuntu 26.10 deb tooling; does not change the application | None |
| [#295](https://github.com/frandavid100/leaf/pull/295) | Experimental AppImage tooling; does not change the application | #285, stays open until an AppImage is published |

- Issues closed on publication are listed in `data/releases/closures.json`.
- Changing a style in Leaf rewrites it in the ODT without its border, as in alpha.45. After recovering an
  interrupted session, the ODT is written without the markup kept from the original file.
- David's testing is pending before any publication. Nothing was tried in Microsoft Word.

## Second candidate, 27/12/2026

Not published: saving an ODT lost formatting that alpha.45 kept.

- Engine update #292 ([PR 301](https://github.com/frandavid100/leaf/pull/301)): changes,
  validation and limits in [WordCraft 0.22 update](WORDCRAFT_022_REVIEW.md).
- `cargo test --locked`: 253 tests. The full native CI suite passes on the PR.
- The speed figures below were measured with WordCraft 0.17.0 and not repeated.
- #292 closes when this candidate is published.
- David's testing with real documents is pending before any publication.

## First candidate, 13/11/2026

Candidate prepared on 13/11/2026 at David's request, after a review of size,
speed and clarity. It closes no issues. WordCraft, its revision, dependencies,
patches and the release profile are unchanged.

## Changes

| PR | Change | Measured effect |
| --- | --- | --- |
| [#289](https://github.com/frandavid100/leaf/pull/289) | Review, Outline and thumbnails refresh after a typing pause (300/250/400 ms trailing debounce) instead of after every keystroke | Main-loop time between 30 keystrokes, 600 paragraphs: Review ~4,800 → ~680 ms; Outline ~815 → ~410 ms; Pages ~1,490 → ~460 ms |
| [#290](https://github.com/frandavid100/leaf/pull/290) | Fields and the table of contents are recomputed on a worker thread after a typing pause; the result is installed only if document, selection and pending format are unchanged | Longest stall at a pause: 139 → 72 ms (44 pages), 461 → 51 ms (131 pages) |
| [#287](https://github.com/frandavid100/leaf/pull/287) | Autosave keeps the preference in memory and runs the ODT check only in document-file mode, cached by revision | ~2.0 → ~0.8 µs per tick; ODT check (0.08–0.58 ms) no longer runs on idle ticks |
| [#288](https://github.com/frandavid100/leaf/pull/288) | CI: the workflows35 pointer test waits for keyboard focus before pasting | 5 failures in 9 runs → 0 in 20 |
| [#294](https://github.com/frandavid100/leaf/pull/294), [#296](https://github.com/frandavid100/leaf/pull/296) | Diagnostics declared in one module with an index; product code reaches hooks only through `diagnostics::flag` | No behaviour change |
| [#286](https://github.com/frandavid100/leaf/pull/286), [#297](https://github.com/frandavid100/leaf/pull/297), [#298](https://github.com/frandavid100/leaf/pull/298) | Historical reports archived in `docs/history/`; contributor documentation translated to English | Documentation only |

## Validation

- Each PR passed the full native CI suite before merging.
- Every behaviour-changing PR (#287, #289, #290, #294) was compared locally
  against the previous build under Xvfb: the 29 GUI checks invoked by CI gave
  identical results. For #290, a dedicated check confirmed that the
  cross-reference and the table of contents update, the caret is kept and one
  undo step is added.
- `cargo test --locked`: 248 tests.

## Limits

- Speed figures come from synthetic documents on a two-core virtual machine
  with the cairo software renderer. They show the relative change, not the
  absolute time on real hardware.
- Undo and Redo still refresh derived fields synchronously.
- Accessible-text rebuilding was measured at 2–3% of the per-keystroke cost and
  was deferred; Orca behaviour is unchanged.
- Human testing on GNOME OS is pending: David tests this candidate before any
  publication.
