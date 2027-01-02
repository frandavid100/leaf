# Leaf with real documents

A manual audit with 10,000 public Word documents. It is not a release requirement. First run:
28/12/2026, for item 61 of David's second list.

## The documents

[NapierOne](http://napierone.com.s3.eu-north-1.amazonaws.com/index.html), of Edinburgh Napier
University (Simon R. Davies, Richard Macfarlane, William J. Buchanan), on the AWS Open Data
program: 5,000 DOCX and 5,000 DOC, 1.4 and 0.8 GB. All of them are used, with no selection.
They are mostly from British public bodies, 2012 to 2021, and saved by Word: forms and
reports are frequent, and there are hardly any novels, theses or languages other than English.
Do not add them to the repository or to a public page.

## How to repeat it

```sh
cargo build --release --locked --example real_documents
python3 tools/real_documents.py fetch ~/napierone
python3 tools/real_documents.py run ~/napierone/docx ~/audit/docx     # 4 minutes, 4 cores
python3 tools/real_documents.py run ~/napierone/doc ~/audit/doc
python3 tools/real_documents.py report ~/audit/docx --against ~/audit-before/docx
```

`run` goes on where it stopped, so use a new folder for each version. It keeps the saved
copies, 1.4 GB. The report counts documents, not cases, and with `--against` it names the first
ones that got worse. For each document Leaf opens it, lays it out, types and undoes, saves it as
DOCX and ODT, and reopens both:

- **problem**, **not saved**: must stay at zero, except the edits that protection refuses.
- **refresh changes**: what saving updates on purpose (indexes, fields).
- **docx changes**, **odt changes**: what differs after reopening. Many are the same look
  written otherwise.
- **xml gone**: elements the source had and the saved copy has none of. Most are aids Word
  writes for itself. Compare with the earlier run instead of reading it as a list of losses.
- **pages**: compared only where the page count Word stored agrees with the breaks it recorded.

Drawing is not judged by the report. `run … png` draws the first three pages, to compare with
LibreOffice by eye. LibreOffice is often the wrong one of the two.

## Results of 28/12/2026

Before: `e6e8f6d`, alpha.48's candidate. After: the change that adds this file.

| 5,000 DOCX | Before | After |
| --- | ---: | ---: |
| Crashes, hangs, or failures to open or reopen | 0 | 0 |
| Could not be saved as DOCX (protected, with fields) | 81 | 0 |
| Index rewritten, or other fields updated, on saving | 245 | 53 |
| A number on paragraphs taken out of their style's list | 39 | 0 |
| Refused as ODT | 2,751 | 0 |
| Same page count as Word (1,542 with a reliable count) | 1,394 | 1,434 |

5,000 DOC: no crash, hang or failure to open. All were saved as DOCX and opened again.

### What the documents contain

| Feature | Documents | | Feature | Documents |
| --- | ---: | --- | --- | ---: |
| Tables | 66.3% | | Columns, unequal columns | 3.3%, 1.2% |
| Floating objects | 50.8% | | Tracked insertions or deletions | 2.2% |
| Text boxes | 26.2% | | Charts | 1.5% |
| Fields to fill in, or protection | 15.6% | | SmartArt | 0.7% |
| Floating tables | 14.7% | | Several indexes | 0.3% |
| Footnotes | 8.4% | | Comments (none in notes or headers) | 0.3% |
| Index | 5.3% | | Equations | 0.2% |
| Enforced protection | 4.7% | | Ink | 0.1% |
| Embedded objects | 4.6% | | Macros | 1 document |

### What is still wrong

- **Page breaks.** 93.0% of the documents where Word recorded its breaks have its page count.
  Where most of the text is in a font other than Arial, Calibri, Cambria, Times New Roman or
  Courier New (10.7% of all), substitutes now take the missing font's room: 107 of 159 became
  141. In total 44 documents came closer to Word and 8 moved a page away.
  The extreme cases are 4136 (24 pages, Leaf 340), 2172 (3, 58) and 0012 (40, 53).
- **Several indexes.** 17 documents have more than one. Saving rewrote their lists of figures and
  tables without links, and a bibliography; now it leaves them alone. Update Indexes rebuilds each
  one: in those whose text hasn't changed since, the entries are the ones Word wrote, also for a
  contents limited to one appendix.
- **Columns.** 160 documents have columns and Word's own breaks, 2,110 of them; Leaf breaks at the
  same place in 74%. Two causes were fixed: a title beside a logo in a narrow column went on under
  the logo (3082), and a logo inside a table of the header pushed the text down (62 documents have
  one). Six more documents have Word's page count and none lost it, among the 3,829 with breaks
  and a count. Forms made of many short table rows still fit about one row too many per page (4009).
- **Floating tables.** 734 documents have them. In 53, Leaf drew text over other text where
  LibreOffice did not; now in 20, most for other causes (footers, framed paragraphs).
  Word splits some tables placed on the page (3133, 1481, 1369); Leaf does not.
- **Drawings.** Text boxes under a picture, half-drawn covers, canvases without their picture, text
  boxes sent to the next page and cut WordArt are fixed; of 658 documents with old or custom
  drawings, the first pages of 34 changed: 31 for the better, 3 only in stacking order, as the file
  asks. Every preset shape is drawn as itself since 30/12/2026: before, about 35 kinds in some 65 DOCX
  and 103 DOC were the nearest one or a rectangle. In 30 DOCX whose older drawings count in very fine
  units, the pictures and texts of a cover or a diagram piled up in a corner (4964). Still wrong:
  WordArt is not stretched to its frame (4755).
- **Number of pages.** Since 01/01/2027, 1,459 of 1,542 DOCX have Word's.
- **Charts.** 74 DOCX have charts that Leaf draws. Since 30/12/2026 their letters, titles, labels,
  legends and axes follow the file, columns with a line over them show both, and 3D charts are drawn
  flat instead of as an empty box; all 74 were looked at beside LibreOffice. What is drawn by hand over a
  chart (12 DOCX) is shown since 01/01/2027. Pattern and gradient fills are missing.
- **Ink.** Only 5 documents have drawings made by hand in Word, 15 in all. Each is kept on saving
  and drawn at the size of the picture Word keeps of it, pen included; before, dots vanished and a
  signature was slightly shrunk (3641). Ink without that picture would show an empty box; none of
  the 5,000 has any.
- **Colors.** Headings black on black are readable again in 139 documents, and percentage patterns
  are drawn in their gray. Striped and crossed patterns are still drawn as their plain fill.
- **Forms.** 209 documents only let you fill in their form (174 with a password), 12 are read-only
  and 12 only take comments. Of 518 with fields or protection, 516 were filled in, saved and
  reopened; the other two rightly refuse (1401 is read-only, 4655 only takes comments). In 11 forms
  Word leaves some sections free, and they can now be edited; that came after the count above.
  Fields that the author disabled stay so.
- **Lost in DOCX.** A button in the header now says so when a document is opened, in 190 of the
  5,000 at first: space between cells (48) and text fitted to its cell (22), both saved since
  29/12/2026, color changes in pictures (41, all saved since 30/12/2026), shadows and other effects
  (40, now 6), embedded files whose picture stays (21, now 2), picture bullets that a paragraph shows
  (16, all saved) and pattern fills (10, all saved). Earlier counts here were higher because they
  included spacing of zero, unused bullets and effects that Word had turned off.
- **Tracked changes.** 118 of the 5,000 carry them. Every listed change can now be accepted or
  rejected alone; in 12 documents, resolving one of formatting also resolved the text it covered.
  Accepting or rejecting all of them leaves none in 115; two are protected forms, which rightly
  refuse, and 2822 keeps the ones inside its equations.
- **ODT.** Nothing is refused or lost in Leaf: a copy of the document goes in the file. The 5,000
  were saved and reopened without a failure, and saving the reopened one again wrote the same
  document. 4,758 came back identical; in the other 242, only settings that Leaf removes on
  purpose for privacy (author names, application data) or joined pieces of text with the same look
  differ. Half were saved in 22 ms or less, 99% in 285 ms; the slowest took 1.5 s. All of them take
  2,160 MB, and 1,758 MB without the copy (1,516 MB as DOCX).
- **ODT in other applications.** Of 60 documents saved as ODT, compared with the DOCX as LibreOffice
  shows both, 54 have the same page count, and the median likeness of their pages went from 0.60 to
  0.86 (1 is identical). Some fields, page settings and effects have no form in OpenDocument: only
  Leaf shows them, and it says so after saving.
- **ODT made in LibreOffice.** In 141 converted ones, Leaf warned of form fields in 19, fields in
  6, sections in 5 and effects in 3.
- **DOC.** Tables whose rows have different cells came out broken; they are fixed. The page count
  changed in 1,196 of the 5,000. Of 170 compared with LibreOffice (one of every 25; the rest of
  the 200 were not converted), 130 have the same count (116 before) and 12 differ in more than
  one page or 5% (24 before); 9 moved away and 32 came closer. Floating tables are not placed
  (1132), and some header cells lose their shading.


## Repeated on 29/12/2026, for alpha.49

After ODT saving, the new menus, the long sessions and the macOS fonts. The 5,000 DOCX gave the
same results as before: all opened, saved and reopened, and 1,434 of 1,542 have Word's page count.

The 5,000 DOC were also all opened, saved and reopened. Two faults were found and fixed:

- An index, or any field whose result has several paragraphs, opened as one line (175 documents), with the codes
  of the fields inside it in view. Its paragraphs and links are kept now, and saving no longer
  rebuilds those indexes.
- A line whose own object fills the page went with it from page to page: 4648 took 55 pages
  instead of 6. It was new, from the floating tables.

Left as it is: a field over several paragraphs other than an index, saved as DOCX and opened again,
keeps its text but no longer as part of the field.

Nothing here was compared with Word itself.

## Page breaks one by one, 29/12/2026, after alpha.49

The count of pages hides breaks in the wrong place. In the 1,542 documents where Word recorded its
breaks, 5,624 of them have enough text around to find the same place in Leaf. Leaf breaks there in
4,633 (4,603 before the fixes below). 15 documents gained breaks and none lost any:

- Space between table cells, which 168 documents have, most only in a style they don't use. Six
  gained breaks. How much room Word leaves was worked out from them.
- Floating tables taller than a page, which now start at their own offset: five.
- Rows with an empty line below the text of a cell with a hidden end mark: four.

The 10,000 documents were opened, saved and reopened again. No DOC changed. 15 DOCX changed their
number of pages, and 10 of them now have the number that Word saved in the file. 4914 is a page
closer, and four moved a page or more away: 3073, 3533, 4716 and 2172, which was already far off.

Then the columns of tables were kept as Word saved them, and text turned in its cell stopped widening
its column. 1,439 of the 1,542 DOCX have Word's page count; of the breaks compared, 12 documents gained
some and 1 (0012, whose fonts are missing) lost some. The page count in the summary of a DOC gives a second
measure: of 3,354 with two pages or more, 2,489 have Word's number, 57 more documents than before and
11 fewer. The rest of what is saved and reopened came out as before.

## What DOC files say about their formatting, 29/12/2026

The reader of older Word files skipped much of their formatting, so it was missing on screen and in
the DOCX saved from it. Tables inside a cell lost their grid in about 220 of the 5,000, with the
text kept as loose paragraphs. Shading, languages, text frames, floating tables, cell margins,
column widths, page borders and the document's own settings were left out too. They are read now.

A page break in a DOC no longer leaves a blank page when the text before it fills the page: files
older than Word 2007 keep the break at the foot. Text that turns off its style's bold came out bold
instead. In files older than Word 2013, text after a tab stop set past the right margin went to the
next line. The empty paragraph that ends a cell after a table inside it took a line, which Word
doesn't give it. A row that only has Word 97's mark against splitting is split between pages, as in
Word. With all of it, 2,861 of the 3,354 DOC whose page count Word saved have Word's number: 2,489
before.

All 10,000 were opened, saved and reopened again without failures. Of the DOC, 249 change something
when saved as DOCX and read back, 3,401 before. In DOCX, 23 changed their number of pages: 13 now have
Word's, and 0837, 0974, 0975 and 3076 had it and lost it. Counting where each page starts, in the
3,833 DOCX that record it, 22 are nearer to Word and 16 further.

Word also records a page start at the beginning of a continuous section, where there is none: leave
those out when comparing.

Fonts embedded in a document serve every document open in the same process. When only the letters
used were embedded (13 of the 5,000 DOCX), another document in that font mixes two faces.

Build `examples/real_documents` with the language data (`CRAFT_I18N_DIR`): without it, documents
with automatic hyphenation come out with other pages.

## Where pages end, 30/12/2026

The 3,833 DOCX where Word recorded its page starts were compared again, one break at a time. Word
also marks the row after one split between pages, halfway down the page: about 1,000 marks that say
nothing and no longer count. Of the 25,824 starts left with text to find them by, Leaf has 20,435 in the same
place, 179 more than before. 2,600 documents have all of them.

| Cause | Nearer to Word | Further |
| --- | ---: | ---: |
| Lines in MS Gothic, SimSun and similar fonts, usually a check box | 52 | 13 |
| Room above footnotes, only in documents made for Word 2013 or later | 16 | 5 |
| Segoe UI Symbol, and blank fields wider than their cell | 14 | 1 |
| Line breaks that clear a picture | 10 | 0 |
| Rows where only some cells have borders | 8 | 0 |
| A note's mark alone on the next line | 5 | 1 |
| Continuous sections on other paper | 4 | 1 |
| Floating tables raised a little | 2 | 0 |

2817, with a picture as tall as the page in its header, has Word's 2 pages instead of 68; 3705 went
from 31 to 13 (Word 7) and 2172 from 1,240 to 58 (Word 3).

All 10,000 were opened, saved and reopened without a failure, and nothing new is lost. Page counts
hardly tell: 1,441 of 1,542 DOCX have Word's (1,440 before) and 2,862 of 3,354 DOC (2,861). A page
that ends right does not always change the count, and one line can.

### Rows and objects at the foot of the page

The next round, against the one above: 20,708 starts in Word's place, 273 more; 100 documents nearer
and 7 further.

| Cause | Nearer to Word | Further |
| --- | ---: | ---: |
| Where a row splits, the space after a paragraph counts | 42 | 5 |
| A row that would leave a cell empty goes on whole | 23 | 0 |
| Objects that ran off the foot of the paper | 12 | 1 |
| Rows whose first paragraph has *Page break before* | 9 | 0 |
| Automatic space between two lists | 8 | 0 |
| The empty line below an index | 5 | 1 |
| Banners as wide as the page in Word 2010 headers | 2 | 0 |

All 10,000 were opened, saved and reopened without a failure and nothing new is lost. 1,442 of 1,542
DOCX have Word's number of pages: 8 reach it, 3 leave it (1156, 1785 and 2913, all with as many
breaks in place as before or more). Of the DOC, 4 reach it and 2 leave it.

Tried and left as they were, because Word's marks say so: page break characters inside a table cell
do nothing (honouring them, 14 nearer and 43 further), and the space after a cell's last paragraph
goes with contextual spacing (keeping it, 1 and 11).

### Fonts the computer lacks

The next round: 351 more starts in Word's place, 110 documents nearer and 20 further.

| Cause | Nearer to Word | Further |
| --- | ---: | ---: |
| Each letter as wide as in the missing font, not only the average | 70 | 4 |
| Room for the border that closes a split row | 32 | 11 |
| Objects in the header or footer that the text goes around | 17 | 3 |

Of the documents mostly in Verdana, 43% had some page start out of place, and 51% of those in Foundry
Form Sans; now 26% and 31%, like those in Arial (27%). The widths come from what 3,796 public PDF
files of NapierOne record for each font's characters, one vote for each file. No font file was read.

All 10,000 were opened, saved and reopened without a failure and nothing new is lost. 1,450 of 1,542
DOCX have Word's number of pages; counting those with fewer recorded breaks too, 33 reach it and 3
leave it (0040, 3991 and 4802, the last two with more breaks in place than before).

### Fields, lists and tables kept together

The round after that: 100 more starts in Word's place, 37 documents nearer and 1 further.

| Cause | Nearer to Word | Further |
| --- | ---: | ---: |
| A heading goes with the rows its table moves with | 13 | 0 |
| Double and triple borders take the room of all their lines | 10 | 1 |
| Long citations and references break into lines like typed text | 9 | 0 |
| Rows kept together that no page can hold start on a page of their own | 9 | 0 |
| The tab after an empty list number | 1 | 0 |

These documents came from a second look at the ones that still fail: in 200 of them LibreOffice agrees
with Word and not with Leaf. Lists that don't state their indents had another fault, which was not in
the page breaks: they lost the indents of their style.

Two things were tried and left alone. Breaking a word longer than the line where the line has room,
instead of starting it on the next one, brings 7 documents nearer and takes 40 further away; and
automatic hyphenation makes no difference.

All 10,000 were opened, saved and reopened without a failure and nothing new is lost. 1,449 of 1,542
DOCX have Word's number of pages (one less: 3686, whose five page starts are now all in Word's place,
and none was before).

### Frames of text and what pictures look like

A frame (`w:framePr`) takes what it doesn't say from its style, paragraphs that share one go below each
other in it, and one anchored to the text stands where it says. 8 documents have more page starts in
place and none fewer: 21,462 of the 25,736 compared, from 21,444. A width, height or distance that a
frame leaves automatic is now written too: the first run found 57 documents where it became the style's
after saving.

The color changes, shadow, glow and soft edges of pictures, embedded files that float, picture bullets
and the shadow of older shapes are kept on saving (see "Lost in DOCX" above). All 10,000 were opened,
saved and reopened without a failure, and nothing more is lost. 1,450 of 1,542 DOCX have Word's number
of pages.

## Repeated on 1/1/2027, after beta.2

All 10,000 were opened, saved and reopened without a failure. The pages and the changes after saving are
the same in every one as on 30/12/2026, after the charts: 1,457 of 1,542 DOCX have Word's number of
pages, and 8 of the 5,000 lose something (effects 6, embedded files 2). Only dates that update
themselves changed, in 14 documents.

Repeated the same day with the corrections of PR 424: 1,459 of 1,542 have Word's number of pages, and
6 still lose something, always effects: the two embedded files stood in text boxes, which now keep them. They are
the figures of the [website](../site/README.md).

What the counts of DOC files above don't include, in beta.3: many tables appear and are saved without the
lines of their cells; numbers and bullets that come only from a paragraph's style are missing (190 files), and so
are the right highlighter colors (367). The text is kept. Beta.4 corrects the three (see below).

Of the 5,000 DOC, 838 have something that Leaf doesn't read: form fields (489, whose text stays),
embedded files (306, whose picture stays), shadows, 3D and gradients (91), patterns (7), equations (4)
and pictures that can't be read (2). Freely drawn shapes, WordArt and watermarks were missing from 156
and are all read now. The original is never
written over: Leaf saves a DOCX. Leaf says so on opening, with the button that DOCX already had (issue
#412). None of them is a Word 6.0/95 file, so what it says of those has not been tried with a real
one, and files with a password say nothing.

Opening without a failure doesn't show that nothing is missing, so the words of each file were compared
with those of the DOCX that Leaf saves. Text boxes with a picture inside (2 DOCX), comments (12 DOC) and
notes with a mark of their own (13 DOC) were lost with no warning; they are kept now.

Repeated again the same day with the drawings of DOC files, what is drawn over a chart and the order in
which objects cover one another: 10,000 without a failure, 1,459 of 1,542 DOCX with Word's number of
pages, and the same differences after saving as before.

## Formatting of DOC files, 1/1/2027, after beta.3

The pages of 1,600 DOC were compared with LibreOffice's, and the formatting codes that Leaf didn't read
were counted in all 5,000. Lost or changed with no warning, and right now: cells without borders (986),
yellow highlighting read as dark blue (367), form fields read as plain text (489, 49 left), notes without
their number (about 300), bookmarks that ended where another did (265), numbers and bullets that come
from the paragraph's style (190), cropped pictures shown whole (81), cells shaded black (31), and bullets
where a list shows nothing (19). Leaf tells of something it doesn't read in 423 of the 5,000, not 838:
embedded files (306), shadows and 3D (66), form fields (49), patterns (7), equations (4) and pictures (2).

## What saving loses, 1/1/2027

The elements and attributes of the 5,000 DOCX were compared with those of the copies Leaf saves. Nearly all
that is missing is harmless: caches, old copies of drawings, colours of the theme written as colours. What did
change the document is kept now: where page borders are measured from and the pages they are on (about 110),
the text shown over links (259), shadows of boxes (about 45) and text boxes that don't wrap (16). Still not
kept: diagonal borders of cells (2 documents use them), and patterns of shading, saved as the plain colour
they look like (about 135).

## Styles and turned drawings of DOC files, 1/1/2027

The 10,000 files again, after the fixes of that morning: nothing new is lost, and the DOC files that change
something when saved and opened again go from 201 to 70, 53 of them only an empty field written more simply.
The styles of Word keep their own names (137 files lost them), and the pieces of a group turned on their side,
text in shapes turned or upside down, and numbers after the end of a section are where Word puts them.

## Embedded files, controls and shadows of DOC files, 1/1/2027

What Leaf says it can't keep of the 5,000 DOC goes from 423 files to 18. Embedded files (601 in 306 files),
equations of older editors (74), controls and Word 97's form fields (672) and shadows (779) are in the
DOCX that Leaf saves, as Word itself writes them. The bytes of each embedded file, and what each control
stores, were compared with the original's: all the same. LibreOffice opens them as objects and controls.
Six of the files have only a picture left: the object was already missing in them.

Still left out: 37 patterns (7 files), 3 embedded files without a picture that can be read, 24 controls and
form fields (3 files), 3D and textures (3 files) and 2 pictures. The 10,000 files again: no failure, the same
pages, and the same differences after saving as before.

## Drawings, WordArt and borders where Word puts them, 1/1/2027

The 10,000 files once more: nothing new is lost on saving. What changes is how pages look. About 110 DOC pages,
those that differ most from the same page in LibreOffice, were looked at one by one, and the faults found were
then counted in all the files: drawings anchored in a table cell (about 100), borders of a thin and a thick line
(120), WordArt (35), tables in a text frame (15) and old logos that came out blank (9). 2,951 of
3,354 DOC have the page count Word saved (2,946 before).

The same look at the pages showed that the character styles of DOC text were never read. 2,630 of the 5,000 DOC
use one (links in 2,321, footnote numbers, strong, emphasis, the author's own); they are kept now, also on saving.

## Shapes of DOC files that older Word versions don't have, 1/1/2027

11 DOC have 88 of them (type 100, with their points), which Leaf drew as boxes; one is a whole bar chart. The
four files whose pages changed were compared with LibreOffice: the outlines are the same. The 10,000 files
again: no failure and the same differences after saving as before. Not drawn yet: the glow and the soft edges
of a shape drawn point by point.

## Lost WordArt, upside-down logos and old shapes, 1/1/2027

Another 90 DOC pages, those that differ most from LibreOffice's, were looked at, and each fault counted in all
the files. Titles of WordArt in line with the text were lost with their words (5 DOC), a loss no check had seen
because the words are inside a drawing. About 30 DOC have a logo that came out upside down. The 10,000 files
again: no failure, no word of the text, comment or note missing that wasn't before, and the same differences after saving.
2,956 of 3,354 DOC have the page count Word saved (2,951 before), and of the 25,726 page starts Word recorded
in DOCX Leaf has 21,641 where Word does.

Then, from the same pages: pictures of a DOC keep being shown in grey, in black and white, lighter or with a
see-through colour (about 180 files); shapes turned and mirrored at once pointed the opposite way (21 files;
three DOCX keep such a shape in both of Word's forms, which settles it); and logos, banners and boxes of a DOC
placed past the side of the paper were cut or not seen (about 150 files). That last rule is only for DOC: covers
of later documents run off the edge on purpose. Objects placed past the foot of the paper stay out of sight: they
are second copies and remains of templates, and would cover questions and addresses.

## RTF and ODT files of other programs, 1/1/2027

NapierOne has no RTF or ODT. Three other sets were opened and saved in Leaf, unedited and edited; don't publish
them either:

- 1,125 RTF files of US agencies, from [GovDocs1](https://digitalcorpora.org/corpora/file-corpora/files/), most
  of them saved by Word.
- 601 RTF and 1,172 ODT test files of LibreOffice. They are the hard cases its users reported, so the numbers
  are not those of ordinary documents. Only the files were used, never its source code.

| | Before | After |
| --- | ---: | ---: |
| GovDocs1 RTF files with something lost on saving, which Leaf warns of | 997 | 26 |
| LibreOffice's ODT files whose text lost something after an edit | about 75 | 42 |
| Failures to open, save or reopen, other than files that are damaged or have a password | 0 | 0 |

- **RTF** kept little more than text and its basic formatting. Now Leaf writes styles, lists, sections, headers
  and footers, notes, comments, tracked changes, tables, pictures, shapes, fields and embedded files. The 26 left
  have embedded files (7), shapes (6), pictures (6), links (5) or others (2) that can't be read.
  Equations still have no place in an RTF file that Leaf writes, and it says so before saving.
- **ODT**: tables of contents that Leaf emptied or made again when any other thing was edited, boxes inside
  boxes, comments inside boxes and notes, deleted tables and pictures, and lists to choose from. Of the 42, most
  differ in what is not the document's text: the number of an index, or the description of a picture that the
  file lacks.
- **Warnings**: Leaf now also warns of pictures in formats it can't read (`.svm`, some TIFF), linked pictures,
  media and other objects of an ODT file.
- **Word files**, which share part of this code: the 10,000 again, with the same result as before.
