# Beta.2: faster typing in long documents, with less memory

Published and verified; this maintenance release claims no issue closures. See [published identity and validation](LATEST_RELEASE.md).

## Contents

| PR | Change |
| --- | --- |
| [#383](https://github.com/frandavid100/leaf/pull/383), [#385](https://github.com/frandavid100/leaf/pull/385), [#388](https://github.com/frandavid100/leaf/pull/388), [#389](https://github.com/frandavid100/leaf/pull/389) | A letter only lays out, draws and refreshes what it changes, and Leaf uses less memory |
| This change | A misspelled word is underlined as soon as the caret leaves it |
| [#387](https://github.com/frandavid100/leaf/pull/387) | Finder offers Leaf, and documents dropped on its icon open |
| [#390](https://github.com/frandavid100/leaf/pull/390), [#391](https://github.com/frandavid100/leaf/pull/391) | Who designs Leaf, and what AI does |

How the speed and the memory were measured: [audit](HOST_PERFORMANCE_AUDIT.md#typing-in-long-documents-30-december-2026).
There are no new functions since beta.1. The engine changes are in
[UPDATING_WORDCRAFT.md](../UPDATING_WORDCRAFT.md).

## Nothing old left on screen

Leaf now draws only what changes, so the risk is an old piece of the page staying on screen. A
script made random edits (typing, deleting, undo, formats, selecting and dragging with the mouse,
pasting, scrolling, zoom) in three documents, with Cairo and with OpenGL in software, at normal and
double density. After each one it compared the window with the same window drawn whole.

It found nothing left over, and one line missing: a misspelled word was only underlined with the
next edit after the caret left it. Beta.1 did the same. The pages are now drawn again whenever
their layout changes (`Current::pages_outdated`), and `tools/typing48-key-test.sh` checks it.

## Real documents

In 500 of the 5,000 DOCX of [REAL_DOCUMENTS](REAL_DOCUMENTS.md), what `examples/page_updates` draws
over a page after each of 16,119 edits is the whole page, except in one, by 2 levels of color in 3
values. The pages of the 10,000 documents are the same as with the engine before.

## Limits

- The speed and the memory are those of one test document, without a graphics card.
- Some complex documents have a page more or less than in Word, and 3D charts are drawn flat.
- Nothing was tried in Microsoft Word, or on a computer with a graphics card.
- The Windows, Mac, ARM, Ubuntu and AppImage packages are built and tested after publishing.
