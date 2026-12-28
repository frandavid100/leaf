# Current state of Leaf

<!-- candidate-alpha:start -->
## Candidate: 0.1.0-alpha.48

Brings the fifty improvements David chose on 28/12 and the fix for the space left when
deleting a word. Waits for David's test and approval.
[Scope and limits](docs/ALPHA48_REVIEW.md).
<!-- candidate-alpha:end -->


## 28/12/2026 — 45 improvements towards GNOME's design, after alpha.48

Items 101 to 145, chosen by David. One Leaf process for all its windows, tabs that become
windows, an Open button with recent documents, clear save failures, notices over the document
instead of dialogs, format panels pinned beside the page, a toolbar that follows the selection,
Page Setup apart from Document Properties, one unit of measure, three named sidebar views,
native shortcuts window and news in About. [Decisions](docs/DECISIONS.md),
[guide](docs/USER_GUIDE.md). Tests: `--gnome145-ui-test`, `tests/toolbar_preferences.rs`; the
earlier interface checks were adapted. Not tried in the installed Flatpak nor in GNOME 51.

## 28/12/2026 — ten thousand real documents, after alpha.48

Item 61 of the second list. 5,000 DOCX and 5,000 DOC public documents were opened, laid
out, edited, saved and reopened: no crash, hang or failure to open. Fixed: protected
documents with fields could not be saved, saving rewrote the index of a document written
elsewhere and could lose its section break, ODT was refused because of the following
paragraph style, and paragraphs taken out of their style's list showed a number. How to repeat
it, the figures and what is still wrong: [real documents](docs/REAL_DOCUMENTS.md). Tests:
`tests/real_documents.rs`. Not compared with Word itself.

Item 60, Word's usual fonts: a font that is missing and has no twin with its measures, such as
Verdana, Tahoma, Gill Sans MT or Century Gothic, is drawn with a substitute scaled to its
average width and line height, measured from public PDF files. Pages break as in Word in 33
more of the 1,542 documents that record it. Test: `tests/word_fonts.rs`.

Drawings missing or covered: older text boxes are stacked as Word orders them, filled shapes
with open paths are filled, canvases show their background picture, WordArt from older versions
shows all its text and objects anchored after a page-wide picture stay on its page. Tests:
`tests/real_documents.rs`. Preset shapes without a drawing of their own remain.

Items 53 and 54, forms and restricted editing: check boxes, lists, dates and text entries, new
and older, are filled in with the pointer or the keyboard. A notice says what a protected document
lets you change and offers to allow editing, asking for the password if it has one. Tests:
`tests/forms.rs`, `tools/forms53-key-test.sh`. Not tried in Word.

Item 62, a discreet notice: when a DOCX has parts that Leaf neither shows nor keeps, a button
appears in the header, names them and offers to save a copy. It appears in 190 of the 5,000
documents. ODT files are not checked. Tests: `tests/losses.rs`, `tools/losses62-key-test.sh`.

Item 51, older Word files: `.doc` opens as a new document, to be saved as DOCX or ODT, and the
original is never written over. Tables whose rows have different cells are no longer broken
([patches](patches/README.md)). Test: `tests/other_formats.rs`.
