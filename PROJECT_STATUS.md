# Current state of Leaf

## 02/01/2027 — opening sooner with less memory, for after beta.4

Against beta.4 in the same run, Leaf uses 12.7 % less memory on average (119 MiB instead of 137, and less in
each of the 13 documents), and a large file opens 13 % sooner. Spelling is checked as each page is drawn,
the file is read while the window is built, and the program keeps together the functions it runs at startup.
Nothing changes in the interface nor in the pages (2,516 documents compared).
Causes, figures and what was rejected: [audit](docs/HOST_PERFORMANCE_AUDIT.md#sixth-round-opening-and-the-program-itself).

## 01/01/2027 — what a save does to the file already there, after beta.4

Checked with every way Leaf writes a file (DOCX, ODT, RTF, Markdown, automatic saving, copies, pictures,
templates), on a full disk, in a folder that refuses new files, on files with a hard link, a symbolic link or
another owner, and on an SFTP server with its disk full. Documents were never lost: the engine writes a new
file and moves it over the old one. Three things were wrong:

- A picture saved over another on a server with no mounted folder went through GIO's `replace_contents`, which
  empties the old one first: with the disk full it stayed at 0 bytes. `server_file.rs` writes a new file
  beside it and moves it. Never call `replace` or `replace_contents` on a file of the user.
- Saving through a symbolic link replaced the link, and the file it leads to kept its old contents.
- The file's group became that of the person saving, which could close a shared document to the others.

A hard link is still separated from its other names, which keep the version before: writing in place would put
the only copy at risk. One engine change; tests: `tests/saving.rs`, the engine's and `tools/files48-key-test.sh`.

## 02/01/2027 — screen readers on Windows and macOS, after beta.4

The GTK of MSYS2 and of Homebrew has no AccessKit, so a screen reader saw nothing of Leaf there.
`packaging/gtk-accesskit.sh` builds the same GTK with it before packaging (the library is kept in the
cache of Actions, by version), and `gtk-accesskit.patch` adds what GTK 4.24 lacks: the text of a canvas
as Leaf's, the announcements, and not closing or hanging with a reader on. Both are Posy's (posy-ui
fccd59b), but here a patch that doesn't fit stops the package. `check_windows_reader.ps1` and
`check_macos_reader.py` ask each system for Leaf's controls and for the text of the page.

## 01/01/2027 — lost WordArt titles, upside-down logos and old shapes, for after beta.4

Titles made with WordArt in line with the text of a DOC were lost, with their words (5 of the 5,000 DOC), and
logos of about 30 DOC were drawn upside down. Boxes take the sides they don't say from their style (51 files),
rounded and other old shapes have the proportions they were given (about 50), text boxes of DOC have no empty
line at their end (about 700), and a paragraph taken out of a list loses the list's indents (76). Check boxes
whose font isn't installed are empty boxes and not unrelated icons (about 60), the text of old headers stays
over its banner, two floating tables that share a border stay side by side, text frames don't cover each
other's text, and an organisation chart in a table row that splits goes whole to one page. Pictures of a DOC
shown in grey, in black and white, lighter or with a see-through colour are shown so (about 180), shapes turned
and mirrored at once no longer point the opposite way (21), and logos, banners and boxes of a DOC that were cut
by the side of the paper are seen whole (about 150). Patch `patches/craft-libs-0.22-box-sides-and-old-shapes.patch`,
6 engine changes; tests: the vendored readers', the engine's and `tests/real_documents.rs`.

## 01/01/2027 — Argentine Spanish with its own dictionary, for after beta.4

Text in Spanish of Argentina was checked with Mexico's dictionary, although Leaf brings Argentina's: "tenés",
"querés" and "decime" were underlined as mistakes. Now it uses its own, and suggests the forms of *vos*. Of the
languages Leaf brings, no other was mixed up. Countries without a dictionary in Leaf (Chile, Colombia...) still
use Mexico's. Patch `patches/craft-libs-0.22-argentine-spanish.patch`; test: `tests/proofing.rs`.

## 01/01/2027 — memory of pictures and contents, for after beta.4

After going through a document with photos, Leaf gives back the decoded pictures that are no longer
in view and the gaps large blocks leave: a brochure stays at 45 MB instead of 80. The recovery copy's
pictures are checked one by one. The first pause after opening a thesis whose contents LibreOffice
wrote keeps 84 MB instead of 127. Typing and opening take as long as before, and nothing changes in
the interface nor in the pages.
Figures and causes: [audit](docs/HOST_PERFORMANCE_AUDIT.md#fifth-round-pictures-and-the-first-pause).

## 01/01/2027 — shapes of DOC files that older Word versions don't have, for after beta.4

Word saves them in a DOC with their points, and Leaf drew a box instead: stars, the bars of a bar chart, the
frames of an organisation chart (88 shapes in 11 of the 5,000 DOC). Shapes drawn point by point, in DOC and
DOCX, also have their shadow and, when open, their dashes. Patch `patches/craft-libs-0.22-doc-outlines.patch`,
one engine change; tests: the vendored reader's and the engine's.

## 01/01/2027 — drawings, WordArt and framed tables where Word puts them, after beta.4

Found by looking at the pages that differ most from Word's in the 10,000 real documents. WordArt was cut, too
small, not turned or not shown at all, a watermark among them (about 35 files). Drawings anchored in a table
cell went to the wrong place: backgrounds and photos (57 files), and those Word places from the page (about
45: logos, lines across the page, the seal of a form). Tables that Word 97 put in a text frame were at the
wrong margin (about 15). A header that takes half the page no longer has the text over it, a page border no
longer leaves the first page empty, and pictures in turned text stay upright. The text after a list number
starts where Word starts it, also in lists made in Word 6. Old logos that came out blank show (9 files), and
borders of a thin and a thick line are no longer a single one (about 120). The text of DOC files keeps its
character styles (links, strong, emphasis and the author's own), which were lost on opening in 2,630 of the
5,000, so it looks as it should and saving keeps them. Patch
`patches/craft-libs-0.22-list-numbers-and-wordart.patch`, 14 engine changes; tests: the vendored readers', the
engine's and `tests/real_documents.rs`.

## 01/01/2027 — embedded files, controls and shadows of DOC files, for after beta.4

Saving a DOC as DOCX kept only the picture of what was embedded in it: Excel sheets, other documents, PDF
files, equations of older editors and the controls of forms. Now the DOCX has them as Word writes them, and
the shadows of shapes too. Of the 5,000 real DOC, 18 still lose something that Leaf warns of, instead of 423.
The notice no longer depends on how many of the same the document keeps: a DOC with one sheet lost and two
kept said nothing. Patch `patches/craft-libs-0.22-doc-objects.patch`, no engine change; tests: the vendored
reader's. Results: [docs/REAL_DOCUMENTS.md](docs/REAL_DOCUMENTS.md).

## 01/01/2027 — styles and turned drawings of DOC files, for after beta.4

Headings, contents and the other styles of Word in a DOC file are now the same styles as in a DOCX, so the
commands that use them (headings, contents tables, comments) use the document's own, and a DOC saved as DOCX
no longer shows them as styles of its author. Of the 5,000 real DOC, 70 change something when saved and opened
again instead of 201, and 53 of those only write an empty field more simply. Pieces of a group turned on their
side had the wrong size and place (25 DOC: organization charts, arrows). Text in a shape that is turned or
upside down stays upright where the document says so (11 DOCX and 9 DOC), and runs along the side in groups.
The empty paragraph that ends a section no longer takes a number of its list, and a box around words makes
its line taller. Patch `patches/craft-libs-0.22-styles-and-turned-text.patch`, one engine change; tests: the
vendored readers' and the engine's.

## 01/01/2027 — citations and sources that Word wrote, after beta.4

Saving a document with Word's citations lost content without saying so. In one of the real files,
"(Montiglio & Cespedes, 2007; Borgermann…, 2010; Moore & Lucas, 2010)" became "(Montiglio & Cespedes,
2007)", because every save with page numbers or an index wrote the citations again from their first
source. The sources lost the fields that Leaf doesn't show (institution, website, kind of thesis…), and the
bibliography was left outside its field, so updating it in Word repeated it. All stay as Word wrote them
now, also with Update Indexes. Patch `patches/craft-libs-0.22-word-sources.patch`; tests:
`tests/bibliography.rs`. Of the 5,000 real DOCX, 7 have sources and 4 have citations.

## 01/01/2027 — lists and rows with a number for a screen reader, after beta.4

- The text index puts each paragraph's number, or "•", before its text. It isn't in the document: any
  offset in it is the start of the paragraph. With 20,000 list items the index takes 11 ms instead of 4,
  after the letter is on screen. A new item in the middle of a list is told with its own number
  (`change_to_tell`), although the ones after it change too.
- The headings of the structure panel are read by their text, and say if they are expanded.
- In that panel, Alt+Up and Alt+Down move the focused section and Ctrl+Z undoes it. The rows are made again
  after each change, so `refresh` gives the focus back to the one of the caret. Moving up goes before the
  previous section of the same or a higher level, as moving down did; before, it could land between a
  heading and its subsections.
- libadwaita marks `AdwSpinRow` as decoration, so its class gets another role at startup (`show_spin_rows`).

## 01/01/2027 — what a screen reader is told, after beta.4

- `accessible_text.rs` gives AT-SPI the formatting of the text (font, size, weight, style of the paragraph) and
  reads bookmarks and the ends of comments and fields as nothing, and a field, an equation or a phonetic guide
  by its text. The list of attributes must never be empty: GTK 4.14 reads its first name without looking.
- The canvas announces headings, the table and its row and column, several selected cells, and bold, italic,
  underline and strikethrough when a shortcut changes them. `say` only announces with GTK's AT-SPI context:
  the one for tests has no function for it, and GTK calls it all the same.
- The page panel is one stop for Tab, at the current page, and the arrows go through it. A scrolled area
  must have a name, or `can_focus` off when nothing inside can be used; `focusable` off leaves Tab stuck in it.
- `accessible_name` removes the name that GTK takes from a button's label. Orca is checked with
  `tools/accessibility_audit.py`. The names and the tooltips of the table tools come from Posy's review.

## 01/01/2027 — dragging tabs could close Leaf, after beta.4

libadwaita (1.5 to 1.10) closed the program in two ways. Each tab has its own tab bar, and the dragged tab is
lost when that bar is hidden or when another tab opens, closes or changes window meanwhile: with the real
pointer and random keys, 8 of 24 runs of 50 drags with GTK 4.14 and 1 of 24 with GTK 4.24. And a tab pulled
out in one move, after closing others, is looked for in a place that no longer exists: every time.

`steady_tabs.rs` is Posy's `tabs` (posy-ui 0a68002), kept the same to compare them. Only the tab in view can be
dragged (the others never could: the press shows them, which hides their bar), and no drag starts for 0.6 s
after tabs change. Every new tab bar needs `watch`, every `close_page_finish` needs `prepare_close` first, and
no tab may be opened or closed while `is_transferring_page`. The 24 runs and eleven fixed cases pass with both
versions of GTK.

## 01/01/2027 — two crashes of GTK that Leaf avoids, after beta.4

- Opening Preferences could close Leaf, about once in 150 times on an overloaded computer (#413). GTK's
  icon cache can take an icon that a loading thread is freeing. `icons.rs` holds a reference to the icons
  of a window before it is shown, so a thread never frees one that will be asked for again. Code that
  shows a window or dialog with dozens of icons should call `icons::keep` first; the children of an
  `AdwDialog` are in `dialog.child()` until then. The fault is still in GTK's main branch.
- With a screen reader, the menus of the toolbar closed Leaf in the AppImage and in the deb on Ubuntu
  24.04 (#437). A button made with a text that then shows something else keeps an empty "labelled by"
  list, and Ubuntu's patch for GTK 4.14 reads its first item. Use `replace_label` instead of `set_child`
  in those buttons; `--gnome145-ui-test` with `GTK_A11Y=test` checks the whole window.

## 01/01/2027 — page borders, text over links and table rows, in beta.4

Saving a DOCX moved its page borders in Word (about 110 of the 5,000 real files) and lost the text shown over
its links (259) and the shadows of boxes (about 45); text boxes that don't wrap were saved as if they did (16).
All are kept now, and page borders are drawn on the pages and from the place their section says. DOC files
also keep page borders (154), the text over links (268), the sections left open in a form (110), and the
outline, shadow and relief of letters. Nine DOC had table rows out of their columns, and lists showed
round bullets where Word has squares. In a form (0114) and a report (2186), shaded paragraphs painted over the
floating tables beside them and hid their cells. Patch `patches/craft-libs-0.22-borders-and-links.patch`,
three engine changes; tests: the vendored readers' and the engine's.

## 01/01/2027 — formatting, forms and notes of DOC files, in beta.4

Opening a DOC file lost or changed formatting without saying so. In the 5,000 real files: cells without
their borders (986), yellow highlighting read as dark blue (367), notes without their number (about 300),
bookmarks that ended where another did (265), lists that come from the paragraph's style without numbers
or bullets (190), cropped pictures shown whole (81), cells shaded black (31), and form fields read as plain
text. Lists whose numbers are hidden showed a bullet (19). All are read now, and written in DOC. Patch `patches/craft-libs-0.22-doc-formatting.patch`; tests:
the vendored readers'.

A note pasted into another note, a header or a text box leaves its mark out, as in Word: its text was lost
on reopening (#428). Layout, from the pages Word saved: turned text in merged cells leaves the last row's
minimum height, a hanging paragraph joins the box before it, and an empty paragraph that only closes a
section ignores its page break before. Tests: the engine's.

## 01/01/2027 — the save question and the language on a Mac, in beta.4

- On a Mac the window that asks about unsaved changes comes to the front first
  (`windows::bring_to_ask`), also before other applications. Before, when quitting from behind, the
  keys could go elsewhere. Other systems are not touched.
- The texts of the interface follow the language that System Settings keeps for Leaf alone because
  libintl reads it. New documents (language, paper) and the units (inches or centimetres) only read
  the variables of Linux, which Finder doesn't set: every Mac got American English and Letter.
  `regional_defaults` now asks macOS when those variables are missing, and the news in About too.
- `tools/check_macos_open.py` checks both with the packaged app. Nobody has tried them on a real Mac.

## 01/01/2027 — drawings as in Word, in beta.3

In DOC files, shapes drawn by hand (74 of the 5,000 real files) were rectangles and WordArt (112) was
missing, Word's own watermarks among it (80); all are drawn now. In DOCX, the text boxes and pictures
somebody drew over a chart are shown (12 files), and objects anchored in different paragraphs (93) or in a
table cell (79) are stacked in the order the file says: text in front of a picture was hidden under it.
A row whose first cell starts with another table goes to the next page with what follows when that table's
text asks for it. Patch `patches/craft-libs-0.22-doc-drawings.patch`; tests: the vendored readers',
the engine's and `tests/real_documents.rs`.

## 01/01/2027 — comments and notes of DOC files, in beta.3

Opening a DOC file lost its comments, all of them, and the footnotes and endnotes that have a mark of
their own instead of an automatic number; nothing said so. Both are kept now. In the 5,000 real DOC files,
12 have comments and 13 have such notes, and none is lost. Comparing the words of each file with the ones
Leaf saves finds no other loss. DOC files of Word 6 and 95 still give only their main text. Patch
`patches/craft-libs-0.22-doc-comments.patch`, with its tests.

The fields of DOC files (dates, page numbers) keep their font and size. The text of `MACROBUTTON` fields,
"Click here" in many templates, is shown in DOC and DOCX.

## 01/01/2027 — text boxes with pictures keep their text, in beta.3

Two faults of the DOCX reader lost text, on screen and in the saved file, with no warning: a text box
filled with a picture was read as the picture alone, and so was an older text box with a picture among
its text. In the 5,000 real DOCX the second one took text from two documents, forms among it. Comparing
the words of each of the 5,000 files with the ones Leaf saves finds no other loss. The picture that fills
a shape in a group is drawn too, as in Word's own covers. A shape that isn't a rectangle shows the whole
picture, not cut to its outline. Patch `patches/craft-libs-0.22-picture-fills.patch`; tests:
`tests/real_documents.rs`. The engine also has three corrections from the review of our proposals: tall
floating tables with footnotes, rows that start a page, and objects taller than the paper.

Turned text in a table row with a minimum height no longer makes the row grow, as in Word: seven of the
76 real documents with such text and recorded breaks start their pages nearer to Word's, and none is
farther. Lines that don't fit are cut at the cell's edge.
A picture moved up from its paragraph over the text before it no longer leaves empty room above (1 document).

## 1/1/2027 — margins, and objects behind the text, in beta.3

A negative top or bottom margin is exact: the header overlaps the text instead of pushing it. Leaf read it as
a plain one and saved it so (14 of 5,000 documents); now it stays, 2186 has Word's 23 pages instead of 28,
and Document Properties shows its size and keeps it exact. An object with the text around it that is
marked as behind the others (323 documents) is drawn and saved so, and one placed past the side of the paper is moved onto it.
A table that goes on on the next page starts below the header's logo in documents of Word 2010, as in
Word. Older WordArt has the outline of its letters, and fits its box inside a group.

Four documents lose an empty page that Leaf left before a page break, and 0117 has Word's 33. An object placed
from the margin goes where the text starts, below a tall header: 13 more pages of 3180 start as in Word.

Arial Black, used in 77 documents, takes the room it takes in Word and is drawn in a bold face when it isn't
installed. A table row whose first paragraph has Keep with next goes to the next page whole instead of
being split, also the last one of its table, and the heading above goes with it: 19 documents have more
page breaks where Word saved them.

## 01/01/2027 — Leaf updates itself on a Mac, in beta.3

The Mac package has [Sparkle](https://sparkle-project.org), which looks for new versions once a day
and installs them (issue #376). `src/gnome/updates.rs` loads it and adds Check for Updates… to the
menu of the application; the windows are Sparkle's. Beta.2 and older have to be replaced by hand.

- `macos.yml` with `publish` signs the package and writes `appcast.xml` in the `mac-updates` branch,
  which is what the installed copies read (`tools/macos_updates.py`). If only its `feed` job fails,
  repeat that job. Without it nobody is offered the version.
- The private key is the repository secret `SPARKLE_KEY`, and only the jobs in Linux have it. The
  package isn't signed by Apple, so **if the key is lost or changed, the installed copies can't be
  updated again**. Neither can they if the branch or the repository moves.
- `CFBundleVersion` grows with the version (`build_number`). Each Mac build updates an older copy with
  a key of its own, refuses a wrong signature and keeps unsaved changes
  (`tools/check_macos_update.py`).

## 01/01/2027 — memory and letters in tables and theses, in beta.3

A letter in a long table, or in a document whose footnotes start again on each page, laid out the
whole document. Now it lays out what changes: it is seen in 18 ms instead of 497 in a table of 87
pages, and in 38 instead of 408 in a thesis. After typing in that table Leaf keeps 137 MB instead
of 205. Recovery copies are checked and listed without loading the document twice, and Home draws
their first page without laying out the rest. Nothing changes in the interface nor in the pages.
Figures and causes: [audit](docs/HOST_PERFORMANCE_AUDIT.md#fourth-round-memory-that-stayed).

## 1/1/2027 — what an older Word file loses, in beta.3

Opening a DOC shows the button that says which parts Leaf neither shows nor keeps, as with DOCX
(issue #412). The reader itself counts what it leaves out (`craft_doc_binary::unread`). It appears in
957 of 5,000 [real documents](docs/REAL_DOCUMENTS.md), most of them for their form fields.

## 01/01/2027 — empty pages and room in real documents, in beta.3

Five faults in the engine, found by comparing Leaf's pages with the breaks Word saved. A heading
that starts with a page break, or an empty heading that closes a section, no longer leaves an empty
page (23 documents). A picture that goes to the next page with its paragraph leaves no empty room on
the page before. Logos after a right tab stay on one line. A footer with a picture taller than half
the page no longer takes the room of the text: one document went from 340 pages to Word's 24.
An object dropped past the foot of the paper stays where it is drawn. Nothing changes in the
interface.

## 31/12/2026 — memory of fonts that aren't used, in beta.3

LibreOffice names a Chinese font (Noto Serif CJK) in the styles of every DOCX it saves. Leaf read
its files whole, 54 MB, as soon as a paragraph had an accent, a curly quote or a page number. Now
it reads them only for Chinese, Japanese or Korean text. The change is in the engine. With those
fonts installed, a blank document with a page number goes from 106 to 44 MB, and a two-page letter
from 133 to 92 MB (Pss, Cairo). The pages look the same.

## 31/12/2026 — pasted links and typing in the choosers, in beta.3

Links pasted from a web page or another program get the Hyperlink style, so they look like links;
the formatting they bring still wins (issue #401, in the engine). The font and language choosers
open with the keyboard in their search field, floating or below the page (issue #402). Escape in it
does what it does in the rest of the panel: go back, or close.

## 31/12/2026 — recent documents in Home, in beta.3

After the documents to recover and the templates, Home shows the same ten documents as Open Recent,
with their first page. Opening or saving a document keeps that page as a small image in the cache
(`src/recent_previews.rs`), drawn in a worker once the window is idle, so Home never opens a document.
With a password no image is kept, and one that existed is deleted when the password is saved; clearing
the recent documents deletes them all. The groups only have titles when there is a history.
In Flatpak, a file opened from Files leaves the list with its permission when the session ends.

## 31/12/2026 — files that another program changes, in beta.3

A document whose file another program changes shows a notice with Reload, in the same tab. Reload
asks only if there are unsaved changes, and reads the whole file before letting go of the document.
Save, also when closing, asks before it writes over that change. Opening the file again shows its tab
with the notice, instead of a second tab. The design is posy-ui's `FileWatch`, shared with Stem and
Petal; Leaf's copy is `src/gnome/disk_watch.rs`.

Automatic saving never writes over a file that was changed, moved or deleted: it pauses, and the
changes go to a recovery copy, as they now do after any other failed automatic save.
`saving::on_disk` says what happened to the file; the stamp is the engine's `Session::disk_stamp`.
It compares size and date. Where folders don't tell of their changes (a network, some Flatpak
grants), the notice waits until the window is active again; saving always looks. Issue #392.

A document saved with Save As in Markdown stayed marked as unsaved. Now that file is its own.

## 31/12/2026 — test versions beside the published one

`packaging/devel-bundle.sh` makes "Leaf Prueba", a Flatpak with its own identifier, icon,
settings and recovery copies, from any executable or candidate. The program learns which
of the two it is from `FLATPAK_ID` (`app_id()` in `src/gnome/mod.rs`), so both packages carry
the same executable. The published packages don't change.
[How to use it](docs/CANDIDATES.md#testing-beside-the-installed-leaf).

## 31/12/2026 — typing speed and memory, in beta.2

In a document of 142 pages and without a graphics card, a letter is seen in 5 ms (134 in beta.1)
and Leaf takes 129 MB, less than half of LibreOffice Writer's 281. Writer is still about 1 ms
sooner. What changed and how it was measured: [audit](docs/HOST_PERFORMANCE_AUDIT.md#third-round-what-a-letter-doesnt-touch).
Four rules keep it so:

- Nothing that a letter changes outside its line may resize the window: write to labels and menus
  that are closed when they open.
- What isn't the letter itself is refreshed after its frame (`refresh_selection`, `sync_soon`).
- Pages are drawn again when their layout changes, not only after an edit (`pages_outdated`).
- The canvas and the thumbnails only draw the children in view (`src/gnome/visible_children.rs`).

## 30/12/2026 — documents opened from Finder, in beta.2

Finder didn't offer Leaf for any document, and Leaf would have ignored it. The Mac package now
declares its types as an alternative, never as the default (`tools/package_macos.py`), and only on
a Mac the application takes the message that macOS sends (`src/gnome/application.rs`).
`tools/check_macos_open.py` checks both in each Mac build. Issue #386.

## 30/12/2026 — the keys of a Mac, in beta.1

In a Mac, shortcuts, clicks, menus and help texts use Command, and Option moves and deletes by words
in the page. Linux and Windows keep theirs. The rules are in `src/mac_keys.rs`, written for the
shortcut of Linux, which is the one the code always sees (`src/gnome/keys.rs`). Some keys are others
because the system has them: Replace is Shift+Cmd+H, full screen Ctrl+Cmd+F, the shortcuts Cmd+/, an equation Ctrl+= and
the date Ctrl+Shift+D. `tools/check_macos_keys.py` types them in the packaged application.

About, Preferences and Quit work in the menu that macOS shows with the name of the application, and
quitting from the Dock asks about unsaved changes. GTK looks for those actions in the application;
Leaf only had them in its window.

## 30/12/2026 — charts, in beta.1

- Charts look as their document asks: size and color of the letters, titles, data labels, legend, axes
  and data table. Columns with a line over them show both, and 3D charts are drawn flat; they were an
  empty box.
- A floating table or a picture that doesn't fit goes to the next page instead of over the text, and
  invisible line separators pasted from other programs no longer show as small boxes.

Seen beside LibreOffice in 74 [real documents](docs/REAL_DOCUMENTS.md). Four engine changes, listed in
[UPDATING_WORDCRAFT.md](UPDATING_WORDCRAFT.md), and a patch to the chart reader (`patches/README.md`).

## 30/12/2026 — shapes and older drawings, in beta.1

- Clouds, callouts, hexagons, brackets and the rest of Word's preset shapes are drawn and saved as
  what they are, with their text inside. They were rectangles, or the nearest shape.
- Older documents (DOC, and DOCX saved in compatibility mode) show their arrowheads and dashed lines,
  and their diagrams and covers no longer pile up in a corner or fall over the text.
- No blank page before some sections, and shading that a text takes off its style stays off.

Seen page by page in [real documents](docs/REAL_DOCUMENTS.md). Five engine changes, listed in
[UPDATING_WORDCRAFT.md](UPDATING_WORDCRAFT.md), three corrections asked for by WordCraft's reviewers,
and a patch to the document readers (`patches/README.md`).

## 30/12/2026 — pattern fills and bevels, in beta.1

- Shapes filled with a pattern in Word, such as the hatched areas of a map, show it and keep it after
  saving as DOCX. They were filled with one color (10 of 5,000 [real documents](docs/REAL_DOCUMENTS.md)).
- The bevels and light of pictures and shapes stay in the document after saving. Leaf draws them flat.

Of the 5,000 DOCX, 8 still lose some effect or embedded file on saving. One engine change, listed
in [UPDATING_WORDCRAFT.md](UPDATING_WORDCRAFT.md), and a patch to the DOCX reader and writer
(`patches/README.md`).

## 30/12/2026 — GNOME 51 for the GitHub Flatpak, in beta.1

The Flatpak published on GitHub used GNOME 49, without support since 18/10/2026. It now uses
GNOME 51, as FlatPark's already did. Suggested in #334 by the person who tried alpha.49 on an ARM
computer.

## 30/12/2026 — how pictures look, and frames of text, in beta.1

What a DOCX lost on opening and saving, from the list in [real documents](docs/REAL_DOCUMENTS.md):

- Pictures made gray, two-colored, black and white or partly see-through in Word look that way, and
  stay so after saving (41 of 5,000 documents lost it).
- The shadow, glow and soft edges of a picture are shown and saved.
- A spreadsheet, slide or other file behind a floating picture stays in the document: it was dropped
  on saving and only its picture was left (19 of the 21 documents where that happened).
- Lists with a picture for a bullet show it and keep it (16 documents), and so do older shapes with
  their shadow.
- Text in frames is where Word puts it: several paragraphs of one frame go below each other, and a
  framed table of contents is no longer written over the top of the page.

Ten thousand documents were opened, saved and reopened again without a failure and nothing more is
lost. Three engine changes, listed in [UPDATING_WORDCRAFT.md](UPDATING_WORDCRAFT.md), and two patches to
the DOCX reader and writer (`patches/README.md`). Tests: the engine's, `tests/image_properties.rs` and
`tests/real_documents.rs`.

## 30/12/2026 — long references, lists and tables kept together, in beta.1

Against the page breaks Word recorded, 37 [real documents](docs/REAL_DOCUMENTS.md) break nearer to
Word and 1 further away.

- A long citation or reference put in by a field no longer runs off the edge of the page: it goes on
  in the next line.
- Lists that don't state their indents keep those of their style, also after saving as DOCX or ODT.
- A heading no longer stays alone at the foot of a page when the table below it goes to the next one.
- Double and triple borders have room for all their lines.

Ten thousand documents were opened, saved and reopened again without a failure and nothing more is
lost. Six engine changes, listed in [UPDATING_WORDCRAFT.md](UPDATING_WORDCRAFT.md), and a patch to the
document readers and writers (`patches/README.md`). Tests: the engine's and `tests/real_documents.rs`.

## 30/12/2026 — fonts the computer lacks, in beta.1

Against the page breaks Word recorded, 110 [real documents](docs/REAL_DOCUMENTS.md) break nearer to
Word and 20 further away, the largest step so far.

- Text in Verdana, Tahoma, Trebuchet MS, Foundry Form Sans and ten more fonts that aren't installed
  is still drawn in another one, but each letter now takes the room it has in the original, so
  lines and pages end where Word's do.
- Text and tables no longer run over a picture or box in the header or footer that they should go
  around.
- The border that closes a table's part at the foot of a page has room for it.

Ten thousand documents were opened, saved and reopened again without a failure and nothing more is
lost. Four engine changes, listed in [UPDATING_WORDCRAFT.md](UPDATING_WORDCRAFT.md), with their tests.

## 30/12/2026 — rows and objects at the foot of the page, in beta.1

The same comparison with the page breaks Word recorded: 100 [real documents](docs/REAL_DOCUMENTS.md)
break nearer to Word and 7 further away.

- Text and pictures no longer go off the page or over each other: a picture near the foot of the
  paper was cut there and now goes to the next page with its line, the text of a Word 2010 letter
  was written over a banner in the header, and the last line of a tight text box was missing.
- Where a page ends inside a table row, no cell is left empty beside the others, and the space
  between paragraphs counts, as in Word. A row marked to start a page does.
- The automatic space between two lists, and the empty line Word leaves below an index, stay; the
  line also after saving and updating the index.

Ten thousand documents were opened, saved and reopened again without a failure and nothing more is
lost. Seven engine changes, listed in [UPDATING_WORDCRAFT.md](UPDATING_WORDCRAFT.md), and a patch to the
DOCX reader (`patches/README.md`). Tests: the engine's and `tests/real_documents.rs`.

## 30/12/2026 — more pages end where Word's do, in beta.1

Found with the page breaks that Word recorded in 3,833 of the
[real documents](docs/REAL_DOCUMENTS.md); 111 of them now break nearer to Word and 27 further away.

- Nothing goes past the edge of the paper in three cases more: a merged cell longer than the page,
  text after a picture taller than the page in a cell, and a wide table right after a page of the
  other orientation, which now starts its own page.
- An object anchored after a page break is drawn on the new page, and the line after a break that
  clears pictures starts below them.
- A header with a picture as tall as the page no longer pushes the text out: a document of 2 pages
  in Word took 68.
- Heights follow Word in lines with check boxes (MS Gothic, Segoe UI Symbol), rows where only some
  cells have borders, blank fields wider than their cell, floating tables raised a little, and the
  room above footnotes. A note's mark stays with the word before it.

Ten thousand documents were opened, saved and reopened again without a failure and nothing more is
lost. Twelve engine changes, listed in [UPDATING_WORDCRAFT.md](UPDATING_WORDCRAFT.md). Tests: the
engine's and `tests/engine_changes.rs`.

## 29/12/2026 — a full disk no longer costs the file an export replaces, in beta.1

Saving a document was already safe: the old file is replaced only when the new one is whole. It was
checked with a disk that really was full, in DOCX, ODT, Markdown and RTF, through a link, and
through the document portal that Flatpak uses. Automatic saving is the same code, and the last
recovery copy stays too. These wrote straight into the file already there, and a full disk left it
empty or cut short; now they write as saving does (`saving::replace_file`): exporting to PDF, saving
an image, saving a font file, and a copy in another format under a name without its extension. A
place without a path, such as a server, still goes through GIO. Test: `tests/saving.rs`, which stops
the writes with a limit on the size of files.

## 29/12/2026 — British spelling and breaks in headings, in beta.1

- *Among*, *inquiry*, *yogurt* and some 50 words more were marked as mistakes in British and
  Australian English: their dictionaries only have the other spelling. Test: `tests/proofing.rs`.
- A column break in a heading or a caption showed as a box in the outline, and went into the table
  of contents, lists of figures, references and PDF bookmarks. It is a space there now. Test:
  `src/navigation.rs`.

## 29/12/2026 — page breaks nearer to Word's, in beta.1

Every page break that Word recorded in 1,542 of the [real documents](docs/REAL_DOCUMENTS.md) was
compared with where Leaf breaks. Fixed, for tables:

- The space between cells was neither shown nor saved in DOCX; now it is both. Text fitted to its
  cell is saved too, but still drawn at its normal width. The button in the header that lists what
  saving loses no longer names either.
- A floating table taller than a page started where the text stood, without its own offset.
- Rows lost the empty line that some cells have below their text.

- The columns of a table are the ones Word saved. Leaf measured the words again and moved them.
  A column still grows for a long word typed in it, and saving in Leaf keeps the widths.
- Text turned in its cell asked its column for the length of a line, not its height.

15 documents gained page breaks in Word's place with the first three and none lost any; with the
columns, 12 more gained some and 1 lost some. Of 3,354 DOC where Word saved a count of two pages or
more, 2,489 have it, 46 more than before. Four engine changes, `patches/craft-libs-0.22-cell-spacing.patch` and
`patches/craft-libs-0.22-laid-columns.patch`. Tests: `tests/engine_changes.rs`.

## 29/12/2026 — the formatting of older Word files, in beta.1

Opening a DOC skipped much of its formatting, and saving it as DOCX lost it. Leaf now reads tables
inside cells, floating tables, cell margins, shading, text frames, languages, columns of their own
widths, page borders and the settings of the document. A page break in an older file stays at the
foot of a full page instead of leaving a blank one, text that turns off a bold style is regular
again, text after a tab stop past the right margin stays on its line, and a cell that ends with a table
has no blank line below it. Of 3,354 DOC with a page count saved by Word, 2,861 have it (2,489
before). Three engine changes and `patches/craft-libs-0.22-doc-formatting.patch`.
Test: `tests/other_formats.rs`. Still not read: spacing in lines, space between the cells of a DOC
table, colors of cell borders and the numbering options of notes.

## 29/12/2026 — Markdown and RTF files are saved in place, in alpha.49

Save writes the same `.md`, `.markdown` or `.rtf` file, and Save As offers both formats. If the
format would leave out part of the document, Leaf says which and asks first.
[Decisions](docs/DECISIONS.md). Code: `src/simple_formats.rs` and `src/gnome/simple_format.rs`.
Tests: `tests/other_formats.rs` and `tools/simple49-key-test.sh`. RTF files lose headers,
footers, equations, text boxes, highlighting and some indents and line spacing; that is the
engine's writer. In a Markdown file, naming the language of a block of code is lost too.

## 29/12/2026 — older Word files with an index, in alpha.49

Found repeating the test with [10,000 documents](docs/REAL_DOCUMENTS.md). The 5,000 DOCX did not
change. In DOC files:

- An index, or a field whose result has several paragraphs, opened as one line with the codes of
  its fields in view (175 of the 5,000). It keeps its paragraphs and links, and saving leaves the
  index as it was. Patch `patches/craft-libs-0.22-doc-tables.patch`, with storytold/craft-libs#9973.
- An object as high as the page could leave up to 50 empty pages before it. Engine change.

Tests: `tests/other_formats.rs`, `tests/engine_changes.rs`.

## 29/12/2026 — long editing sessions, in alpha.49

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

## 29/12/2026 — lists from Word's styles, in alpha.49

Tab before an item of a "List Bullet" list moved it down a little, because Word's list styles
only drop the space between paragraphs of the same style. The item now keeps its style and
takes the list of the next one, unless an item beside it already has that style. Word
probably changes the style instead, but that was not checked. Tests: `tests/typing_keys.rs`
and `tools/retest48-key-test.sh`.

## 29/12/2026 — menus by element and three places for every tool, in alpha.49

Reviewed and approved by David. Each element has one menu, to insert it and to change it, and any
of them can be in the toolbar. Every tool is always in the toolbar, there if it fits, or in the
"More Options" of its section of the menu at the end. The menus of images and tables have one
submenu for each subject, and the alignment buttons move floating images. No function was removed.
[Decisions](docs/DECISIONS.md), [guide](docs/USER_GUIDE.md). Tests: `--gnome145-ui-test` (places,
submenus and menus of the elements), `tests/toolbar_preferences.rs`, `tests/image_properties.rs`
and the earlier interface checks with the new places.

## 28/12/2026 — 45 improvements towards GNOME's design, in alpha.49

Items 101 to 145, chosen by David. One Leaf process for all its windows, tabs that become
windows, clear save failures, notices over the document instead of dialogs, format panels below
the page in narrow windows, a toolbar that follows the selection, one unit of
measure, native shortcuts window and news in About. [Decisions](docs/DECISIONS.md), [guide](docs/USER_GUIDE.md). Tests: `--gnome145-ui-test`, `tests/toolbar_preferences.rs`; the
earlier interface checks were adapted. Not tried in the installed Flatpak nor in GNOME 51.

## 28/12/2026 — shorter menus and preferences, in alpha.49

Items 92 and 93 of David's second list. Nothing was removed: entries used less often go one
level down.

- Document menu: word count and go to page are under Tools.
- Table context menu: Split or Join, and Sort and Calculate.
- The formatting menu lists Text and Paragraph directly when every tool fits.
- Preferences: one short page. New Documents and Corrections While Typing open their own.
  Bottom Toolbar lists the tools in use; the others are under In More Options.
- The toolbar shows font size and text color by default. A toolbar that was already
  customized keeps its tools.
- New documents use A4 except in regions where Letter is usual, and the language of the
  computer with its region. Without a region they keep Letter and en-US.

Tests: `src/regional_defaults.rs`, and the existing interface checks with the new places.
## 28/12/2026 — ten thousand real documents, in alpha.49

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
documents, and in ODT files too (below). Tests: `tests/losses.rs`, `tools/losses62-key-test.sh`.

Items 63 to 66, saving as ODT without losses: comments, notes, indexes, equations, floating
pictures, columns and everything else that Leaf has come back from an ODT file, and none is refused
(964 of the 5,000 were). What OpenDocument can't say goes in a copy of the document inside the
file, which other applications ignore; once one of them saves the file, only what it shows is left.
The same header button says which parts only Leaf will show, and which parts of an ODT made elsewhere can
be lost. LibreOffice also shows Word documents saved as ODT more like the original. An ODT file
is about a quarter larger than without the copy.
Tests: `tests/odt_saving.rs`, `tools/losses62-key-test.sh`.

Item 51, older Word files: `.doc` opens as a new document, to be saved as DOCX or ODT, and the
original is never written over. Tables whose rows have different cells are no longer broken
([patches](patches/README.md)). Test: `tests/other_formats.rs`.

Item 58, floating tables: long ones run on across pages, and they and the text make room for each
other. Leaf drew text over other text, and LibreOffice did not, in 53 of the 734 documents that
have them; now in 20, most for other causes. Test: `tests/engine_changes.rs`. Still wrong: long
tables placed on the page rather than beside a paragraph are not split, and neither `.doc` nor ODT
places its floating tables.

Text on dark cells and paragraphs: automatic color is now white there, which brings back headings
nobody could read in 139 of the 5,000 documents, and percentage patterns are drawn in their gray.
Test: `tests/real_documents.rs`.

Items 67 and 69, tracked changes. Review has a check box that takes the marks off the page, to read
the text as it would be with every change accepted; it changes neither the document nor what is
saved. Each change is accepted or rejected alone: in 12 of the 118 documents that carry changes,
resolving one of formatting also resolved the text under it, and could delete it. Changes in
headers, notes and text boxes are listed too, and saving no longer adds changes of its own when it
brings an index up to date. Tests: `tests/review.rs` and `tools/review67-key-test.sh`. Still wrong:
changes inside an equation are kept but not listed (1 document).

Item 68, comments in notes and headers: none of the 5,000 documents has one, because Word ignores
comments inside notes, text boxes, headers and footers. Leaf wrote them there, so Word would have
lost them. A comment written in a note or a text box now goes on its mark in the text, and Leaf
says that a header can't have one. Test: `tests/annotations.rs`. Comments that a file already has
in those places are shown and kept as they are.

Item 56, columns of different widths: text goes to the wide column as soon as it fits there, and
logos inside a header's table stand at the top of their cell with the text beside them. Measured
against the breaks Word saved in 160 documents ([details](docs/REAL_DOCUMENTS.md)). Engine
`ef22f90d8`; tests: `tests/engine_changes.rs`.

Item 55, several indexes in one document: Update rebuilds each table of contents and each list of
figures or tables from its own instruction (`\b`, `\c`, `\n`, `\t`…), in its own field, with its
links and Word's style. Saving no longer touches the ones a file brings (lists of figures lost their
links, bibliographies were rewritten). A second table of contents can be inserted and edited, and
right click on any index offers Update Indexes. Engine `29d641c88`, patch
`patches/craft-libs-0.22-several-indexes.patch`; tests: `tests/engine_changes.rs`, `tests/toc_import.rs`.

Item 59, ink drawn in Word: only 5 of the 5,000 documents have any. It was kept, but drawn without
the width of the pen, so dots vanished, and saving shrank the picture that other programs show.
Patch `patches/craft-libs-0.22-ink-size.patch`; test: `tests/word_ink.rs`.

## 28/12/2026 — files, versions, tables and drawings, in alpha.48

Items 31 to 50 of David's list, which completes it.

- Files: passwords (kept when saving, no recovery copies), renaming, opening the folder,
  duplicating, inserting another document, and opening or exporting RTF, Markdown, HTML and
  plain text. Those four are copies: saving stays in DOCX and ODT.
- Comparing with an earlier version opens the result in its own tab as changes to accept or
  reject. Documents with a password are refused, because the engine reads from a plain file.
- Tables: sorting, sums and averages, text to table and back.
- Pictures and pages: brightness, contrast, lighter pictures, drop caps, watermark, page
  color, whole page, two pages, a permanent word counter, and remembered zoom and sidebar.
- Text boxes and shapes: inserted from Elements, moved and resized like pictures, and
  changed from their context menu. A text box is grabbed by its border. Rotated shapes show
  an unrotated frame, and lines lean the other way with Flip Vertically.

Tests: `tests/files_and_table_data.rs`, `page_design.rs`, `other_formats.rs` and
`drawings.rs`; `tools/files48-key-test.sh`, `design48`, `versions48` and `drawings48`. Not
tried in the installed Flatpak, where renaming is refused for files given one by one.

## 28/12/2026 — writing and correcting, in alpha.48

Items 21 to 30 of David's list: F4 repeats, Heading 4 to 6 and dash keys, «» in Spanish
text, own replacements, the personal dictionary, cleaning spaces and empty paragraphs,
resolving all changes, converting notes, and hyphenation. Tests: `tests/writing_help.rs`
and `tools/writing48-key-test.sh`. F4 does not repeat typing nor table changes.

## 28/12/2026 — inserting, saving and printing, in alpha.48

Items 14 to 20 of David's list: today's date as text, symbols and emoji, saving a picture of
the document, saving as a template, exporting some pages to PDF, full screen, and the font
of new documents. Tests: `tests/insert_and_export.rs` and `tools/insert48-key-test.sh`. Not
tried in the installed Flatpak, where the Templates folder may be read-only.

## 28/12/2026 — opening, finding and moving, in alpha.48

Items 8 to 13 of David's list. A document reopens where it was left, Ctrl+Shift+T reopens a
closed tab, and documents can be dropped on the window. F3 finds the next match with the
search closed, Ctrl+G goes to a page, and .txt files open as new documents that are saved as
DOCX or ODT. Tests: `tests/finding_places.rs` and `tools/finding48-pointer-test.sh`, which
drags a real file. Not tried in the installed Flatpak, where dropped files depend on the
document portal.

## 28/12/2026 — typing keys and corrections, in alpha.48

First seven of the improvements David accepted. Tab types a tab or changes the list level
instead of leaving the document (F6 still does). Page Up and Page Down move the caret by
what the window shows. There are keys for a nonbreaking space, moving paragraphs, changing
case, strikethrough, subscript, superscript, numbered lists and line spacing. Preferences
can turn off each kind of correction while typing. Ctrl+Backspace and Ctrl+Delete leave one
space between the words that remain, which David missed when testing alpha.47. Tests:
`tests/typing_keys.rs`, `tests/everyday_editing.rs` and `tools/typing48-key-test.sh`.

## 28/12/2026 — linked pictures, in alpha.47

Saving a DOCX deleted the pictures that are only linked to another file, also in alpha.45
and alpha.46. They are now kept, drawn as a grey box, and saved with their link, which is
never followed. The change is in the vendored craft-docx ([patches](patches/README.md)).
Tests: `tests/linked_pictures.rs`. Not tried in Word or in the installed Flatpak.

## 28/12/2026 — everyday improvements, in alpha.47

Ctrl+Backspace and Ctrl+Delete remove a word, Ctrl+Up and Ctrl+Down move by paragraph and
Ctrl+Enter inserts a page break. Word Count covers the document and the selection. The main
menu lists recent documents, Open accepts several files, and a file that is already open
shows its tab unless another program changed it. The window title names the document and
Leaf reopens at its last size. Three messages that were always in Spanish are translated,
and Keyboard Shortcuts lists the existing formatting, insertion and zoom keys.
Pending: David's test and recent documents in the installed Flatpak, where each entry
depends on the document portal keeping its permission.

## 27/12/2026 — #300, #284 and #293, in the third alpha.46 candidate

Shortcuts work with non-Latin keyboard layouts, the toolbar font size has a single
pair of − and + buttons, and exporting a PDF warns when characters or pictures would
be missing.
#282 is a missing FlatPark permission (`xdg-templates:ro`), confirmed by David; it
needs a change in FlatPark, not in Leaf.

## 27/12/2026 — cell borders and margins (#265, #268), in the third alpha.46 candidate

Table Properties places borders on the selected cells or the whole table, with line
style, thickness, color and a preview; lines between rows and between columns are separate
choices. The Borders menu in Paragraph, and its repeat button, act on the cells when whole
cells are selected, and it shows a preview and the current color. Cell margins apply to the
table or to the selected cells, which can go back to the table's. The Table menu also empties
cells, deletes one cell, merges only what forms a rectangle and edits the accessible
description, kept in DOCX only: saving as ODT asks for DOCX instead of losing it. Leaf does
all of it without engine changes. Pending: David's test, a screen reader and the installed
Flatpak. Floating tables were left out by #268 itself.

## 27/12/2026 — WordCraft 0.22.0 update

The engine moves from 0.17.0 to 0.22.0 (#292) with Leaf's ODT preservation ported to its
new location. #1, #99, #152 and #277 are not fixed by it; #281 improves only in part.
It ships in the third alpha.46 candidate, which David has to test before publication.
[Changes, validation and limits](docs/WORDCRAFT_022_REVIEW.md).

## 12/11/2026 — risk-free cleanup

First PR of the size, speed and clarity review. The 44 alpha and sweep reports
move from `docs/` to `docs/history/` with updated links; the workflows of
closed investigations (alpha31-locale-check, clipboard217) and three old,
unreferenced CI screenshots are removed and remain in the git history;
`ARCHITECTURE.md` no longer starts with a version note; outdated comments
(egui, saving) are corrected. No changes to behavior, dependencies, engine or
publishing. Validation: formatting, Python tests, catalogs, links and
`cargo test --locked` (247 tests).

## 11/11/2026 — experimental deb package for Ubuntu 26.10

Published as an additional alpha.45 download for a volunteer with Ubuntu 26.10
amd64, at David's express request. It keeps the executable and the 44 files of the
published tree byte for byte; it uses Ubuntu's libraries and private resources in
`/opt/leaf`. Installation/reinstallation, the EN/ES interface, resources,
DOCX/ODT/PDF and preferences pass CI in an Ubuntu 26.10 container.
The volunteer's own desktop test is still pending. No new alpha or APT repository
is created; deb updates are manual.
[Installation, source, checksum and limits](docs/UBUNTU.md).

## 11/11/2026 — store listing submitted to FlatPark

David asks to resume the FlatPark listing. AppStream uses the four approved
screenshots with their original transparency, corners and shadow. A static
metainfo and icon update is prepared in the fork, with the missing bilingual
release notes for alpha.44/.42/.41/.40. At David's request, the EN/ES description
is renewed following the README: power and simplicity first, alpha and AI last.
The executable does not change and no alpha is published. The earlier automation
was not integrated: it remains reserved for FlatPark. David approves the result
and [PR #1139](https://github.com/flatpark/flatpark/pull/1139) is opened, with no
conflicts. Its CI needs authorization from a maintainer. Publication and checking
in the client are still pending; #185 stays open. [Review and draft](docs/FLATPARK_GALLERY_2026_11.md).

## 11/11/2026 — README and approved screenshots

The public presentation uses the current blue icon and four real screenshots
provided and approved by David: front page, layout, review and the underline
menu. The text summarizes the current features, declares the vibe coding and
distinguishes FlatPark, with updates, from the manual bundles and experimental
Windows. [Provenance](docs/screenshots/README.md). No new alpha is published
and the store gallery is not considered updated; #185 keeps that work.





Usual procedure: a validated RC for testing; after David's approval, promotion
of the same files without recompiling. [Process](docs/CANDIDATES.md).

## Alpha.41: final review and authorized direct publication

On 9/11/2026 David authorizes publishing this delivery automatically when done,
without waiting for another personal test. #233–#237 are incorporated: large
thumbnails in Start, fixed footer, single style, native dropdowns and fixed
spacing/icons. Validation of the new source precedes publication; the previous
RC remains as historical evidence, not as validation of these changes.
[Scope, tests and limits](docs/history/ALPHA41_FINAL.md).

#152 stays open: the reproduction without GTK confirms that WordCraft 0.17
keeps the formatting when deleting text and then the empty paragraph, but
transfers it when deleting the whole paragraph. #1, #52, #99, #171 and #185 also stay open.
The deferrals of public screenshots, Weblate and occasional Windows are kept.

<!-- published-alpha:start -->
## Latest verified release: 0.1.0-beta.4

[Release](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-beta.4). Closed issues: none.
Still open: #348, #377, #378, #379, #384, #393, #403, #404, #405, #413, #415, #437.
[Source, validation and limits](docs/LATEST_RELEASE.md).
<!-- published-alpha:end -->

## Published and verified: alpha.38 — start view and recovery

[Release and downloads](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.38).
#207 and #209 closed. Includes the fix for #208/PR #210: the Navigation/Review
tabs stay fixed and shared by all views.
New windows and tabs offer titled rows for templates and recoveries only when
they contain items, followed by the editable sheet.
Recovery replaces its old menu/dialog; when typing, the rows slide smoothly
upward without deleting pending copies or blocking input.

215 Rust tests, nine Python tests and 891 complete messages in English/Spanish.
Optimized native suite, GNOME 49 installation and GNOME 51 prefix passed;
final comparison of the executable, tag and thirteen public files verified.
WordCraft 0.16.0, permissions, patches and the occasional Windows version are kept.
[Sources, execution, digests and limits](docs/history/ALPHA38_START_VIEW.md).

Reports that stay open: #1, #52, #99, #107, #152, #171, #185.

## Urgent fix after alpha.37 — #208

The bottom Navigation/Review bar belongs again to the fixed container of the
sidebar. The top selectors keep their scrolling; the duplicated mode bars of
Structure and Review are removed. David's clarification corrects the earlier
scope of #200. Merged into main through
[PR #210](https://github.com/frandavid100/leaf/pull/210), with the full native
suite passed. Also distributed and checked as a Flatpak with alpha.38. [Scope and tests](docs/SIDEBAR208.md).

## Published and verified: alpha.37 — scrolling, focus and dialogs

[Release and downloads](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.37).
#199–#204 closed: gallery and page with shared scrolling, sidebar controls
inside their content, integrated adaptive dialogs, position restoration that
new input can cancel, focus continuity and name suggestions
when saving. Re-layouts of a page with a gallery also recover its image
without moving the browsing position.

214 Rust tests, nine Python tests and 893 complete messages in English/Spanish.
Optimized native suite and GNOME 49 and GNOME 51 installations passed;
the same validated bytes were published, with tag and thirteen public files verified.
WordCraft stays at 0.16.0. The limits of #171, the deferrals and the
store and Windows work in their own conversations are kept.
[Source, tests and limits](docs/history/ALPHA37_INTERFACE.md).

Eight reports remain: the previous seven and the new proposal #207 for template
and recovery rows, filed after this alpha was published.

## Published: first experimental version for Windows

[Windows 0.1.0-alpha.36-windows.1](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.36-windows.1), published on 8/11/2026: per-user installer and x86_64 ZIP with GTK/libadwaita,
dictionaries and translations included. 210 Rust tests on Windows and 211 on Linux;
nine Python tests and 892 complete messages. ZIP moved to a path with spaces/ñ,
en/es interface, DOCX/ODT/PDF, preferences, windows, installation and removal
checked automatically. Complete notices added without changing the executable,
and final packages checked again before publishing; four public assets
with SHA-256 digests and the source tag verified. Occasional Windows deliveries;
no other Linux alpha is started and no issues are closed for this port.
[Sources, execution and limits](docs/WINDOWS.md).


## Published and verified: alpha.36 — interface review

[Release and downloads](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.36). #177/#181/#182/#186–#191 closed,
including the new #191: literal search and compact options, fonts inside
Properties, split Copy/Paste rows, recovery of the tab space,
stability and menus of Structure, and an exact marker for dragging images.

#171 remains partial and open. The gallery uses real thumbnails over each new
document; the Flatpak uses the XDG templates folder in read-only mode by default.
Choosing another folder is disabled in the sandbox because the portal
grants write access and refuses to withdraw that permission. Host access is not widened.

211 Rust tests, nine Python tests and 892 complete en/es messages; optimized
native suite, GNOME 49 and GNOME 51 prefix correct. Same validated bytes,
without recompiling; tag and thirteen public files verified.
[Source, tests and limits](docs/history/ALPHA36_INTERFACE.md).

Seven remain: #1/#52/#99/#107/#152/#171/#185. David's deferrals and the engine
integration blockers are kept. The new public screenshots
remain David's responsibility; this delivery already fixes #186/#191.

## Store listing and release notes — #185

Prepared: the approved English/Spanish description, the light/dark colors and
a shared source of release notes for AppStream and GitHub. The previous
screenshots are kept with immutable references. It is not a new executable version.
FlatPark PR #1074 awaits authorization/acceptance from its maintainers. The new
screenshots can now be prepared after fixing #186/#191; checking the published
catalog in Bazaar is still pending.
[Process, editorial source and limits](docs/STORE_METADATA.md).

## Published and verified: alpha.35 — accepted proposals

[Release and downloads](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.35). The thirteen issues #170–#182 are
implemented and closed: next style, personal templates, paste without formatting,
moving sections, format painter, advanced search, document
fonts and external images. [PR #183](https://github.com/frandavid100/leaf/pull/183)
and [lifecycle fix #184](https://github.com/frandavid100/leaf/pull/184).

205 Rust tests (fifteen new regressions), four Python tests and 879 en/es messages;
real controls and gestures at 1/2 scale, GNOME 49 installation and FlatPark
GNOME 51 prefix passed. The same validated bytes were published, without recompiling;
tag, identity and thirteen public files checked.
[Source, execution, scope and limits](docs/history/ALPHA35_WORKFLOWS.md).

A modified next style requires DOCX when the ODT exporter would lose
the choice. The templates folder is read without modifying the originals.
#84 was already checked and closed by David in the testing conversation.

Updated: 8 November 2026. This page describes the present;
the [history](docs/history/README.md) keeps earlier deliveries and decisions.

## Where to work

- Repository: https://github.com/frandavid100/leaf
- Active branch, build and PR target: **`main`**. ApexDesk is kept in
  `archive/apexdesk-main-2026-11-02`; `wordcraft-saving` is still available.
- [Integration of histories and validation](docs/MAIN_MIGRATION.md).
- [How to resume the project](docs/CONTINUING.md), [architecture and file map](docs/ARCHITECTURE.md),
  [current decisions](docs/DECISIONS.md), [work plan](ROADMAP.md).

## Reports predating the new proposals

#1/#99/#107/#152 await the integration of the fixes proposed in
WordCraft. #52 is deferred by David's decision. #84 was already tested and closed
in the validation conversation. The new #170–#182 were initially closed with alpha.35; #171 is kept
open after reviewing the design and permissions. The other reopened ones were verified
with alpha.36.
[Historical audit of the blockers](docs/history/REMAINING_AFTER_ALPHA34.md).

## Historical: alpha.33 published and verified — End/Home and zoom restoration

[Release and downloads](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.33),
published automatically on 7/11/2026. #156 closed: the editor receives End/Home
before GTK's scroll shortcuts, and the pending zoom respects a later
navigation, even when End does not change the position because it is already at the end of the line.

#9 has measured native controls and a visible explanation of the spacing; its
specific edited copy still needs confirmation. #99 has a synthetic reproduction of a note in
a table below the footer; it needs an engine fix. Both stay open.

189 Rust tests, four Python tests, 811 complete messages and
[full native suite](https://github.com/frandavid100/leaf/actions/runs/42381417100)
correct. [GNOME 49/51 installations](https://github.com/frandavid100/leaf/actions/runs/42382604979),
final comparison of the executable and
[publication without recompiling](https://github.com/frandavid100/leaf/actions/runs/42384540865)
correct. Tag and twelve public files checked; eleven internal checksums verified.
Published source `529e086d7e6aec85c1ed4409af8c7e55aaa6c8b7`.
Eight remain: #1/#2/#9/#52/#84/#99/#107/#152.
[Evidence and limits](docs/history/ALPHA33_VALIDATION.md).

## Historical: alpha.32 published and verified — WordCraft 0.16 and optimization

[Release and downloads](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.32),
published automatically on 7/11/2026 in accordance with David's authorization.
Engine updated from WordCraft 0.14.0 to the latest stable 0.16.0, with formats
re-copied and residual compatibility documented. ODT keeps notes, comments,
floating images, new basic equations and column widths; the safeguards for
options without demonstrated fidelity are kept. Language data
pinned and licenses included. Native HTML/RTF paste with cancellation of stale
targets; clipboard and derived indexes separated to make review easier.

The measured tests reduce repeated traversals of the index (80→0) and ruler
refreshes (160→80) during 80 cursor movements; medians for that phase ~5–10%
lower. This is not extrapolated to the whole application, nor is lower overall memory claimed.
[Integration, results and limits](docs/WORDCRAFT_016_REVIEW.md).

189 Rust tests, four Python tests, 810 complete English/Spanish messages and
[full native suite](https://github.com/frandavid100/leaf/actions/runs/42371069496)
passed. [GNOME 49/51 installations](https://github.com/frandavid100/leaf/actions/runs/42372618858)
and [promotion without recompiling](https://github.com/frandavid100/leaf/actions/runs/42374275590)
correct. Eleven internal checksums and the twelve public files verified.
Published source `2524dbc789cfbfa0f3b6e153fde16f1df5887b8a`.
The initial update did not close additional reports. The later review
closed #100: note numbers and navigation verified in this same release.
After that initial review nine remained: #1/#2/#9/#52/#84/#99/#107/#152/#156.
[Pending checks and limits](docs/history/ISSUE_TRIAGE_AFTER_ALPHA32.md).

## Historical: alpha.31 published and verified

[Release and downloads](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.31),
published automatically on 7/11/2026 with David's authorization. In this last
pass #135, #149, #150, #151 and #155 are closed: Navigation selector, review
with the panel hidden and Paragraph, Text and Table settings. It accumulates the earlier
alpha.31 candidates. WordCraft and its dependencies keep the pinned revision.

[Full native suite](https://github.com/frandavid100/leaf/actions/runs/42360443648),
[GNOME 49/51 installations](https://github.com/frandavid100/leaf/actions/runs/42361339472)
and [promotion without recompiling](https://github.com/frandavid100/leaf/actions/runs/42362957503)
correct. 187 Rust tests, four Python tests and 811 complete English/Spanish messages;
the eleven internal checksums and the twelve public files match by SHA-256.
Published source `e3bdb1f318cd078d7e24e0a7fef8c84e3a192756`.

When alpha.31 was published, ten reports remained open: #1, #2, #9, #52, #84, #99, #100, #107, #152 and #156.
Columns #1/#2 are worked on separately in WordCraft; engine/host limits and cases
without a reproduction are not presented as resolved.
[Implementation, identity and limits](docs/history/ALPHA31_REMAINING.md).

## Historical: third alpha.31 candidate — Captions and navigation

#121, #124, #126 and #127 completed: shared Elements properties,
explicit association of images/tables and captions, reversible Show Caption,
navigation with typed targets and temporary decoration of the relationship.

[The verified candidate](https://github.com/frandavid100/leaf/actions/runs/42304211527/artifacts/13547105434)
passes the full native suite (187 Rust tests, four Python tests and GTK
controls), GNOME 49 installation and a relocated FlatPark archive on GNOME 51. Includes
clicks/keyboard, DOCX, history and checks in English/Spanish, light/dark and
1×/2× scale. The original font/paste/canvas regression is kept unchanged.
The eleven checksums of the download have been verified. [Source, checksums and limits](docs/CAPTION_OWNERSHIP.md).

Package source `da5b3f96c672eceb41218855e73ffba0897c126d`; native executable from
`486a8b2c2050f09a6ffd31ce47cacab48e5051f8`. This candidate required approval before being published; the new authorization
for automatic publication of the last pass replaces that requirement.

#132 closed on 7/11/2026 after David's check with an identical copy
of the original document: he confirms it seems fixed in his environment. Neither the original
trigger nor the specific responsible fix has been identified. Creation of numbered captions is limited to the body and DOCX;
imported captions without an explicit association are not assigned by proximity.
After that candidate #135 was reopened and #149–#152 appeared; they were not
part of those four closures. The last pass described above sets their current state.

## Historical: second alpha.31 candidate — Native interface

[Candidate for testing](https://github.com/frandavid100/leaf/actions/runs/42265503961/artifacts/13527444066), without automatic publication.
#134, #135 and #136 closed: aligned headers, native Pages/Structure selector
and shared refinements of Text, Paragraph, Style and Elements. #133 is kept.
The ruler rejects events from floating surfaces, preventing the font
selector from losing focus and diverting the keyboard to the document.

178 Rust tests, four Python tests and 824 complete English/Spanish messages.
[Native CI](https://github.com/frandavid100/leaf/actions/runs/42263872786),
[GNOME 49 / FlatPark GNOME 51 installations](https://github.com/frandavid100/leaf/actions/runs/42265503961)
and [menus actually translated in both environments](https://github.com/frandavid100/leaf/actions/runs/42269593968)
passed. Download, eleven checksums and installed screenshots checked; the original
font/paste regression keeps its sequence and assertions.

Package source `79292491050943559df21d9082657fe38ee46254`; executable from
`179ef4bec1609c355c3dae325c3358fd6bb948a8`, with equivalence and bytes checked.
[Scope, identity, checksums and limits](docs/history/ALPHA31_UI_VALIDATION.md).
At that delivery 13 issues remained: #1, #2, #9, #52, #84, #99, #100, #107, #121, #124, #126, #127 and #132.
At that delivery alpha.30 was still the latest public version and the
candidate had to be tested and approved. The later authorization of automatic
publication replaces that requirement for the last alpha.31 pass.

## First alpha.31 candidate — Historical, replaced by the second

The [first candidate](https://github.com/frandavid100/leaf/actions/runs/42230422027/artifacts/13510771784)
only closed #133 on top of the Alpha.30 interface. It passed 175 Rust tests, four
Python tests and the GNOME 49/51 installations. In that delivery the
experiments for #134–#136 were withdrawn after installed input failed; 16 issues remained.
Its [identity and evidence](docs/history/ALPHA31_VALIDATION.md) are kept as history.
The second candidate incorporates that fix and resolves the three interface
reports after isolating the ruler's event capture.

## Previous published version: alpha.30

[Release and downloads](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.30).
Published automatically with David's authorization, after passing the
[native CI](https://github.com/frandavid100/leaf/actions/runs/42184270093),
[GNOME 49 and FlatPark/GNOME 51 installations](https://github.com/frandavid100/leaf/actions/runs/42187179877)
and [promotion without recompiling](https://github.com/frandavid100/leaf/actions/runs/42189125319).
Published source `85d0134e413f1cb4587e2cf2de9d9928a1e85a1c`; executable from
`3f898df0f42f280d932eaa2bb3790dd6b45d1190`, with equivalence and bytes checked.
The 12 public files match the candidate by SHA-256.

Seven issues closed in this pass: #122, #123, #125, #128, #129, #130 and #131.
Includes a stable image viewport, cursors, thumbnails by caret, a navigable
index, review cards, Text/Paragraph and Pages/Structure Navigation.
Accumulates the whole alpha.29 candidate. 173 Rust tests, four Python tests and 855 complete
English/Spanish messages. [Evidence, checksums and limits](docs/history/ALPHA30_VALIDATION.md).

When alpha.30 was finished 12 remained open: #121/#124 partial, #126/#127 pending canonical caption
association, and the eight old ones #1, #2, #9, #52, #84, #99, #100 and #107. The
engine is not updated and pending requirements are not hidden through partial closures.

## Alpha.29 candidate: incorporated into alpha.30

[PR #110](https://github.com/frandavid100/leaf/pull/110) integrates the pass
#99–#109 and #111–#121, plus the basic equation editor (#56).
[Full native validation](https://github.com/frandavid100/leaf/actions/runs/42142299796) and
[packaging and GNOME 49/FlatPark 51 installations](https://github.com/frandavid100/leaf/actions/runs/42143216380) passed.
Candidate source `361a25c286a1a06f6c007b9abdf23d7d1d36b8e3`; executable source
`25ae0ba569bc374e84ad78d0a314fe7b9c611b5b`, with equivalence checked.
171 Rust tests, four Python tests and 837 complete English/Spanish messages.

19 issues resolved: #56, #101–#106, #108–#109 and #111–#120. Review brings together
corrections, suggested changes and comments; Text/Paragraph use rows and
Elements shares the object tools. Includes rulers that snap to
0.5 cm, automatic references, notes, and improved images and thumbnails.
Cases #99, #100, #107 and #121 keep pending work or limitations;
#1, #2, #9, #52 and #84 stay open. [Evidence and limits](docs/history/ALPHA29_VALIDATION.md).

The alpha.29 candidate was not published separately: its changes are distributed in
alpha.30, authorized and verified. The manifest and SHA256SUMS identify the
files. [Candidate process](docs/CANDIDATES.md).

## Previous delivery: alpha.28

[Release and downloads](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.28).
[Native CI, GNOME 49 Flatpak and GNOME 51 FlatPark archive](https://github.com/frandavid100/leaf/actions/runs/42057994674)
complete. Source `d2ba113d9ed2bc0dbb4794732c6035a195cba755`.

Includes per-section zoom and navigation/thumbnails (#89, #94, #95), floating
images with wrapping, spacing and mouse gestures (#53), footnotes (#55),
automatic index (#54), captions and cross-references. [PR #98](https://github.com/frandavid100/leaf/pull/98)
integrates native controls through WordCraft's public APIs. Layout invalidation
when changing an image's wrapping was also fixed.

151 Rust tests, four Python tests and 766 complete English/Spanish messages.
Verified: history, interface, languages, HiDPI, update from alpha.27,
file and print portals, reinstallation, AT-SPI text and Orca output.
These are automatic checks; they do not replace human tests on devices.

Editing/saving/reopening and PDF were checked with external samples from
Word and Writer, including a note imported from Word. [Evidence and limits](docs/history/ALPHA28_VALIDATION.md).
These advanced structures require DOCX: the ODT safeguards still prevent
losses. Engine, renderer, dependencies and patches were not modified.

The [public gallery](docs/screenshots/README.md) uses four real screenshots of the
installed Flatpak, expressly authorized by David. Leaf's AppStream listing
is updated; FlatPark keeps another copy that its maintainers must
update to incorporate the new gallery and description.

## Previous delivery: alpha.27

[Release and downloads](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.27).
[Full native CI](https://github.com/frandavid100/leaf/actions/runs/41995941521)
and [packaging and GNOME 49/51 installations](https://github.com/frandavid100/leaf/actions/runs/42000544951)
passed. Release source `1259aa95fbde9650fe17d5a9476cb4d1e73685cc`;
the executable reuses the validated build from `74865717f99d63bab8000f1470db7b42718ba761`,
with source equivalence checked by CI.

Includes the tarball requested by FlatPark, with `bin/` and `share/` at the root,
its checksum and `flatpark-smoke.log`. The test installs the archive through
extra-data in `/app/extra/leaf` with GNOME 51 and verifies English/Spanish translations
and spell checking. The usual bundle uses GNOME 49 and verifies updating
from alpha.26, interaction, saving through the portal, printing and Orca/AT-SPI.
The first tarball test failed because Flatpak omitted the reserved directory
`extra` when exporting the test package. The corrected checker uses a local HTTP
download with checksum and `apply_extra` during installation.

FlatPark has accepted the inclusion; its publication in the catalog is pending
packaging by its maintainers. Notify them of changes to desktop/icons/
metainfo and future runtime requirements. The tests above are automatic.

## Previous delivery: alpha.25

[Flatpak x86_64](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.25).
[Native and installed CI](https://github.com/frandavid100/leaf/actions/runs/41649488931)
passed. Includes collapsible comments, style previews and changes
to thumbnails and rulers. Integration with the system language settings
(#84) and the specific checks for scrolling and dragging
margins (#83, #87) are still pending.

[Alpha.24](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.24)
added section properties, translucent rulers and dictionary import.

## Compatibility validation for the MVP

[Audit with LibreOffice Writer](https://github.com/frandavid100/leaf/actions/runs/41630136413).
The DOCX sheet created in Writer keeps Leaf's edit, the table cells
and the 24-point spacing when reopened. The exported PDF keeps the edited
text and the table content. The CI report records differences
in the links between sections and in excluding text from spell
checking after saving from Writer. The original spacing case (#9)
is still awaiting reproduction.

## Previous delivery: alpha.23

[Flatpak x86_64](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.23), source `9cda589709aff7d0c21446c9b9b105b0d0750acc`. [Native and installed CI](https://github.com/frandavid100/leaf/actions/runs/41606977263) passed and download checksums verified. #64, #65, #7 and #37 closed.

## Previous delivery: alpha.22 — formatting, comments and printing

[Flatpak x86_64](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.22).
Source: `1cda6b2df2eeabd46dbc3331c5adb64c452b679f`. GNOME 49 and update
from alpha.21. [Native and installed CI](https://github.com/frandavid100/leaf/actions/runs/41597951947)
passed. The eight public files, the checksums and the package source verified.

Includes WordCraft 0.14.0, its specific API for printing, the optimization of the
Styles panel and the client cleanup. Seven closures: #66–#68, #70, #71,
#73 and #74. #69 stays open for the dictionary installation link.

## Review of formatting, comments and insertion

[PR #72](https://github.com/frandavid100/leaf/pull/72) compacts Font,
Size, Text, Paragraph and Styles (#66–#71), adds an editor for comments and
replies in the sidebar (#73) and shares the Insert submenu between
Document and the context menu (#74). The [review report](docs/FORMAT_POPOVER_REVIEW.md)
records the comparison of prototypes and the pending reproductions of
columns (#1, #2), breaks (#65) and dictionaries (#69).

## Additional review: integration and code clarity

David authorizes reviewing the use made of WordCraft 0.14 and cleaning up the client's structure,
formatting and redundant work. The PDF API is integrated for printing,
controllers and dialogs are separated and traversing hidden styles is avoided.
[PR #63](https://github.com/frandavid100/leaf/pull/63) is merged after passing the
[native CI](https://github.com/frandavid100/leaf/actions/runs/41508412922). [Research and scope](docs/WORDCRAFT_014_REVIEW.md).

## Previous delivery: alpha.21 — WordCraft 0.14.0

[Flatpak x86_64](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.21), published and verified on 2 November 2026.
Source/tag: `3849d2973670ba05093f178108bab182778579f1`. GNOME 49; update from alpha.20.
Independent download of the eight public assets, checksums and source checked.
Bundle: 11028040 bytes; SHA256 `6b332768aeb50d26c8db44f769a5e014fa71fb546fffc413591bcf2ad2290f40`.

Engine updated to WordCraft **0.14.0**, commit
`5cd53f184aab11def13b7fced18727159b9bc96a`, with a new copy of formats and the
four ODT patches reapplied. Usual optimized profile kept.

**Four closures:** #18, #48, #51 and #61. Theme selector reviewed in the eight
earlier installed variants; thin white rulers per sheet and only transient;
Undo/Redo with the same AdwSplitButton as Paragraph; Font/Size with
bounded widths and Size on a full row. Hidden rulers let clicks through.

141 Rust tests, four Python tests, 678 gettext messages, formatting and links correct.
[Full native and installed CI](https://github.com/frandavid100/leaf/actions/runs/41496070439) passed, including interaction,
HiDPI, update/reinstallation, portals, printing and existing Orca regression tests.
Final installed screenshots reviewed in light/dark and narrow windows at 1×/2×.
[Result and limits](docs/history/ISSUE_SWEEP_ALPHA21.md) ·
[evidence](docs/history/ISSUE_SWEEP_ALPHA21_VALIDATION.json).

Status: **50 closed and 10 open**: #1, #2, #7, #9, #37 and #52–#56.
The synthetic audit of the updated engine keeps automatic index, notes,
equations and floating images in DOCX; ODT still loses those structures and
the safeguards are kept. Their complete interfaces are not implemented.
No human validation of Wayland, IME, devices or arbitrary documents is claimed.
Weblate PR #57 stays separate; the archive, reference branch and earlier
tags are kept.

## Previous delivery: alpha.20 (historical state)

[Flatpak x86_64](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.20),
published on 2 November 2026. Source/tag: `e5d65dde0c788ef563b5263dbcf3e4e823df92ba`.
GNOME 49; update from alpha.19. Eight public assets and digests recorded
by GitHub. Bundle: 11,059,320 bytes; SHA256
`0e178093f421f08be493086198943c042c4e719d431506a8381a41de89e90e5b`.

**Six reports closed:** #49–#51 and #58–#60. Fading cursor, Repeat,
Undo/Redo histories, Navigation/Comments icons and pages tooltip.
The ruler (#48) and the GNOME selector (#18) are implemented and pass the automatic
tests; they stay open to complete the installed visual comparison.
Leaf also blocks saving to ODT notes, equations, automatic index and floating
images that the exporter would lose; their complete interfaces (#53–#56) are still pending.

141 Rust tests, four Python tests, 678 gettext messages and optimized build correct.
[Native CI](https://github.com/frandavid100/leaf/actions/runs/41466739518) and
[installed Flatpak](https://github.com/frandavid100/leaf/actions/runs/41471767320)
complete, with source equivalence checked before reusing the executable.
Includes gestures, update/reinstallation, portals, printing and the existing Orca
regression; the eight theme screenshots also verify the actual change by keyboard.

When alpha.20 was closed, the execution environment disconnected. Still pending were
the complete visual review of its installed screenshots and the independent
download of its assets; publication, source/tag and digests are confirmed
by GitHub. No human validation of Wayland, IME or devices is claimed.
[Scope and pending items](docs/history/ISSUE_SWEEP_ALPHA20.md) ·
[evidence](docs/history/ISSUE_SWEEP_ALPHA20_VALIDATION.json).

Historical state of that delivery: **47 closed and 12 open**. Releases, tags, the
ApexDesk archive, wordcraft-saving and the separate Weblate PR are preserved.

## Previous delivery: alpha.19

[Flatpak x86_64](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.19), published and verified on 2 November
2026. Source/tag: `1f8694dd8cf51c8f981baf8aa23093ea4e09b625`. GNOME 49 runtime;
update from alpha.18, eight public assets and checksums verified.
Bundle: 10,984,832 bytes; SHA256
`71656fe9c658fff1f24804f2ee7c2ed9d9086de72919b66053594efa9ffdf39c`.

**Nine reports closed:** #25, #26, #28, #34, #35 and #44–#47. Readable font
lists and stable typing, links with Ctrl+K/context/visible URL, dragging
by paragraphs, heading context and review/bookmark settings.
128 Rust tests, four Python tests, 588 gettext messages and optimized
build passed. The [native CI](https://github.com/frandavid100/leaf/actions/runs/41439845294) and the [installed validation](https://github.com/frandavid100/leaf/actions/runs/41442198035) have also passed, including update,
portals, printing and automated Orca. [Scope](docs/history/ISSUE_SWEEP_ALPHA19.md) ·
[evidence](docs/history/ISSUE_SWEEP_ALPHA19_VALIDATION.json).

#35 was actually reproduced on GNOME 49 (`18,75` ended up as `75`) before fixing
the numeric filter and the focus of the delegates during repagination. Both
fields were verified with a real keyboard; this is not equivalent to a human Wayland/IME test.
State when finished: 41 closed and 18 open. The new features,
the engine limits and the later reports keep their own scope.

## Previous delivery: alpha.18

[Alpha.18, Flatpak x86_64](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.18),
published and verified on 2 November 2026. Source and tag:
`a8207cbdb5b11f050373287a44aecd835aefd50c`.
ID `io.github.frandavid100.leaf`, GNOME 49 runtime; update from alpha.17.
Bundle: 10,956,624 bytes; SHA256
`2c3aeff8a530f7ba644825a099922f53c30a93b743487e79146fde9974c783e5`.
Public download of the eight assets, checksums and source checked.
There is no automatic feed and no publication on Flathub.

**Ten reports closed:** #5, #6, #14–#16, #30 and #40–#43. Includes table mouse
gestures, inherited language/review, compact Text, exact GNOME icons,
native selection and active heading according to the caret. [Scope](docs/history/ISSUE_SWEEP_ALPHA18.md)
and [evidence](docs/history/ISSUE_SWEEP_ALPHA18_VALIDATION.json).

123 Rust tests, four Python tests, 587 gettext messages and the full native graphical
round passed. Installed Flatpak: update/reinstallation, portals,
text input, printing, links and automated Orca/AT-SPI regression.
[Full CI](https://github.com/frandavid100/leaf/actions/runs/41402369921).
This is not equivalent to human tests of all documents or devices.

DOCX keeps the inheritance and the review exceptions. ODT flattens language
inheritance; Leaf requires DOCX for disabled default review or explicit
exceptions with review enabled that ODT would lose. WordCraft was not altered.

**Historical state after alpha.18: 32 closed and 20 open, out of 52 reports.** Remaining were
#1, #2, #7 and #9 from the initial pass. During the work #44–#52 appeared and
#18, #25, #26, #28, #34, #35 and #37 were reopened. Their new requirements remained
pending from that delivery; alpha.18 did not consider them resolved. The fourth
review and its updated result are described above.

The [earlier alpha.17](docs/history/ISSUE_SWEEP_ALPHA17.md) and its results are kept
as history. The Paragraph arrow test was simplified and now sends movement
and click consistently, without adding capture controllers to the tested case.

## Completed cumulative delivery

**Navigation** integrates bookmarks under their heading, with section folding;
those before the first heading appear at the beginning. The third tab is left
only for **Comments**: each thread shares a bubble, with separators between
messages and guides for replies. All actions and history are kept.
[Details](docs/BOOKMARKS_COMMENTS.md).

**Spelling and Grammar** keeps the side list, without initial instructions
or a corrections block. Clicking a row only selects and shows the text.
The entry in the document menu is removed; F7 and the side selector open it.
Corrections remain in the text's context menu; the new pass changes
review to per-document inheritance, with preferences only for new documents. [Details](docs/PROOFING_SIDEBAR.md).

**Properties → Information** allows editing title, subject, author, keywords
and category. Apply confirms metadata, page and headers in a single undo
step; Cancel discards the form. The document author does not change the
identity of new comments. [Usage](docs/USER_GUIDE_ES.md).

DOCX keeps the five fields and the threads. The pinned ODT exporter **omits
comments and category, and converts bookmark ranges into positions**.
Leaf prevents losing comments/category when saving ODT, proposes DOCX and keeps
recovery if direct autosave is incompatible. The other four fields
are kept in ODT. Engine, dependencies, vendor and patches remain intact.
The upstream reproduction is documented; no issue has been opened from here.

The earlier organization and continuity review is finished and validated:
[review](docs/MAINTAINABILITY_REVIEW.md), [evidence](docs/MAINTAINABILITY_VALIDATION.json).

## What is implemented

| Area | Status and details |
| --- | --- |
| Documents | DOCX/ODT, editing, formatting, styles, tables, inline images, undo/redo and saving. [Guide](docs/USER_GUIDE_ES.md) |
| Page | Columns, properties, headers/footers, page fields and per-section options. [Headers](docs/HEADERS_FOOTERS.md), [options and language](docs/PAGE_OPTIONS_PROOFING.md) |
| Review and annotations | Side list of errors, check-as-you-type in Preferences, bookmarks and comment threads. [Review](docs/PROOFING_SIDEBAR.md), [annotations](docs/BOOKMARKS_COMMENTS.md) |
| Interface | Overlaid ruler, histories and format repetition; GTK4/libadwaita, tabs/windows, search/replace, thumbnails/headings, native context menu and adaptive controls. |
| Output and recovery | PDF, printing through the portal and autosave/recovery preferences. [Printing](docs/KEYBOARD_PRINTING.md) |
| Languages and appearance | 678 gettext messages, English/Spanish and dark pages. [Translations](docs/TRANSLATING.md) |
| Accessibility | Plain text, cursor and selection through GtkAccessibleText; real automated AT-SPI/Orca test. [Scope](docs/ACCESSIBLE_DOCUMENT_TEXT.md) |
| Performance | Bounded thumbnails, invalidation of affected layers and closed search without redundant work. [Measurements](docs/HOST_PERFORMANCE_AUDIT.md) |

## Limits that remain open

- Fidelity of complex documents; [ODT](docs/ODT_PRESERVATION_2026-10-31.md)
  and [limits observed with Writer](docs/INTEROPERABILITY_AUDIT.md).
- Columns: David reports failures with unequal widths and separators when applying
  columns to selected text; he also observes them in WordCraft. [Human report
  and test scope](docs/TEST_RESULTS.md). Awaiting a minimal reproduction;
  keeping DOCX properties does not prove a correct visual layout.
- Floating images, table handles, formulas and other advanced features
  not yet implemented. They are not considered tasks authorized by this list.
- Complete accessible semantics for tables/images/fields and advanced AT
  operations; extensions and human validation deferred by the user.
- Human confirmation of Wayland/fractional scaling/multi-monitor,
  a physical printer and long sessions, when users are available.

## Who owns what is pending

David has provided the main README screenshot, incorporated with its
[provenance](docs/screenshots/README.md). The public presentation and the installation
guide have been simplified; the release notes are still linked in
[docs](docs/RELEASE_NOTES.md). Weblate registration is still pending on David's side.
Do not replace public screenshots with CI ones or repeat the access attempt
in the remote browser.
Translations through PRs are already possible. Preparing for Flathub will require
reviewing its current requirements and human participation; it is not started now.

Check the current issues on GitHub; do not infer their status from this summary.
The [roadmap](ROADMAP.md) separates proposals and deferred work: it does not add
features automatically or block development waiting for testers.
