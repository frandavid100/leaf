# WordCraft formats compatibility delta

## Current: WordCraft 0.22.0

WordCraft moved its ODT code to [craft-libs](https://github.com/storytold/craft-libs),
so the delta moved with it. Upstream: craft-libs at
`c09cc994ba803972cbf7ae7f0c911035a6f43ce4`, the revision WordCraft 0.22.0
(`e059dd7ec2d5477a367195d7789ad085a39a8368`) uses, crates craft-odf and craft-flow
(MIT OR Apache-2.0). WordCraft's own crates come from Leaf's branch, listed in
[UPDATING_WORDCRAFT](../UPDATING_WORDCRAFT.md#engine-changes-carried-by-leaf); this file is
only about the vendored craft-libs crates.

[craft-libs-0.22-compat.patch](craft-libs-0.22-compat.patch) and, applied after it,
[craft-libs-0.22-kept-link.patch](craft-libs-0.22-kept-link.patch) are the whole source delta.
The standalone Cargo manifests resolve upstream workspace dependencies at the same
craft-libs revision, keep their ranges/features and are recorded separately.

To reproduce: copy `src` and `README.md` of `crates/odf` and `crates/flow` at the revision
above to `vendor/craft-odf` and `vendor/craft-flow`, copy LICENSE-MIT and LICENSE-APACHE
from the repository root to both, write the standalone manifests, and run
`patch -p1 < ../patches/craft-libs-0.22-compat.patch` and
`patch -p1 < ../patches/craft-libs-0.22-kept-link.patch` from `vendor`.

craft-flow changes by two lines: the flow model carries No Proof, which it dropped.
Everything else is in craft-odf. The delta preserves:

- Editable header/footer links, disabled variants and otherwise unreferenced
  parts. ODF master pages receive the inherited content; link metadata is only
  restored if the exported copy still agrees with its predecessor. Independently
  edited content stays independent; duplicate parts alone are discarded.
- Writer-compatible dynamic header/footer reservations, standard geometry taking
  priority over stale cached distances, and exceptional overlapping nominal
  margins. Ordinary geometry uses standard ODF properties.
- No Proof overrides and the original language of unchecked text. Standard
  `fo:language="zxx"` interoperates with ODF readers; supplemental metadata retains
  the language for re-enabling review and accepts files from earlier Leaf releases.

- Markup of the opened ODT that the model has no place for (kept-link patch). craft-odf
  keeps it in `Document::kept`, but WordCraft 0.22.0 converts the document to its own
  model and back (`crates/docx/src/model_bridge.rs`) and drops that field, so every save
  rewrote the whole file: style borders, bullet fonts, footer spacing and unused styles
  were lost. The reader now leaves a ticket in `Document::passthrough`, which does make
  both trips, and the writer finds the markup with it. It is held in memory only while an
  open document has the ticket, and never written to a file. What decides whether markup
  can be written as read is unchanged. Drop this patch when upstream carries `kept`.

The kept-link patch also makes the three places in upstream's tests that clear `kept`, to
test writing from the model, drop the ticket too.

With Different Odd & Even Pages off, this patch keeps the left pages' header hidden
(`style:display="false"`), and changes one upstream test for it. The
[Word documents patch](#word-documents-in-odt) goes back to upstream's behavior: LibreOffice then
left the left pages without any header. Leaf recovers it from its copy of the document.

The snapshots are not workspace members. To run upstream's own tests, apply the patch in
a craft-libs checkout (`crates/odf`, `crates/flow`) and run
`cargo test -p craft-odf -p craft-flow --features craft-odf/text`.

### Picture outlines in DOCX

[craft-libs-0.22-picture-outline.patch](craft-libs-0.22-picture-outline.patch) is a second,
independent delta for #267, on crates/docx and crates/wordmodel of the same craft-libs
revision, kept in `vendor/craft-docx` and `vendor/craft-wordmodel`. `PicFx` carries the
outline of a picture's frame, and `a:ln` in `pic:spPr` is read (theme colors and
`pic:style` included) and written; upstream drops it on opening. A custom dash pattern
becomes the plain dash. The matching field and the drawing are in the engine branch's
"Leaf #267" commit: both must change together, because the engine converts between the two
models by field name.

Reproduce it like the first one: copy `src` and `README.md` of both crates, add the
licenses and standalone manifests, and run
`patch -p1 < ../patches/craft-libs-0.22-picture-outline.patch` from `vendor`. Upstream's
tests: apply it in a craft-libs checkout and run `cargo test -p craft-docx -p craft-wordmodel`.
Drop it once WordCraft and craft-libs keep picture outlines themselves.

### Tables of older Word files (.doc)

[craft-libs-0.22-doc-tables.patch](craft-libs-0.22-doc-tables.patch) is independent of the
others, on crates/doc-binary of the same craft-libs revision, kept in
`vendor/craft-doc-binary`. It joins four open upstream proposals and one change of ours:

- storytold/craft-libs#1855 (Pasquale Iannace): row ends whose properties are in the Data stream.
- storytold/craft-libs#1856 (Pasquale Iannace): cell widths, and one grid for rows with
  different cells.
- storytold/craft-libs#2414 (mmazzieri): vertical merges and alignment that only the cell
  records have.
- storytold/craft-libs#9973 (Higgs32584): a table of contents keeps its entries as paragraphs and
  hides their field codes. It opened as one line of codes. Ours extends it to any field whose
  result has several paragraphs, as storytold/craft-libs#12669 does.
- Ours, not proposed upstream yet: rows stored as inserted and resized cells, without
  `sprmTDefTable`, keep their columns.

Reproduce it like the others: copy `src` and `README.md`, add the licenses and the standalone
manifest, and run `patch -p1 < ../patches/craft-libs-0.22-doc-tables.patch` from `vendor`.
Upstream's tests: apply it in a craft-libs checkout, with `craft-doc-binary` replaced by
`crates/doc-binary`, and run `cargo test -p craft-doc-binary`. Drop each part once upstream has it.

### Underlining words only, with any line

[craft-libs-0.22-words-underline.patch](craft-libs-0.22-words-underline.patch) is the
delta for #252 on the four vendored crates. Apply it after the two above. Upstream has
"words only" as one more underline style, so it could only be a single line. `CharProps`
carries `underline_words`, which goes with any of them; the matching field is in the engine
branch's "Leaf #252" commit and must change with it.

- ODT has the property: `style:text-underline-mode="skip-white-space"`.
- DOCX only has it for the single line (`w:val="words"`), used as before. For the others
  the spaces are separate runs without a line, so that Word and other applications show the
  same. `leaf:words` on `w:u` lets Leaf read it back as one property. It is in a namespace
  of its own, listed in `mc:Ignorable` and declared only in the parts that use it: Word may
  drop it; the text still looks the same, as words with a line and spaces without.

To run upstream's tests, apply the three patches in a craft-libs checkout and add
`underline_words: Some(true),` to the exhaustive `CharProps` in
`crates/docx/tests/it/roundtrip.rs`.

### Pictures linked to another file

[craft-libs-0.22-linked-pictures.patch](craft-libs-0.22-linked-pictures.patch) changes only
craft-docx. **Apply it last**, after the three above, with
`patch -p1 < ../patches/craft-libs-0.22-linked-pictures.patch` from `vendor`. Upstream drops,
on opening, any picture whose file is outside the document (`r:link`, an external `r:embed`
target or VML `r:href`), so saving deleted it. The patch keeps the picture and writes the
link back. The link is never followed.

The model has no field for it, so the picture's media key is `linked:` and the target, with
no entry in `Document::media`. The engine needs no change: it draws the grey box of a missing
picture and copies the key as it is. An outside VML picture is saved as DrawingML, like any
other. `src/pictures.rs` knows the prefix. An ODT has the link only in Leaf's copy of the document.
A picture with both a copy and a link keeps the copy only, as before.

A strict export still reports these pictures, as undecodable instead of link only or external
target, and only while they are in the document. Four upstream tests expect the pictures to be
dropped and fail with the patch: `missing_pictures::external_missing_and_link_only_pictures_are_recorded_and_still_dropped`,
`missing_pictures::a_header_pictures_story_is_the_header_part`,
`missing_pictures::vml_image_data_links_are_recorded` and
`alt_chunks::a_picture_dropped_inside_a_chunk_is_recorded_against_the_chunk`. The other 619
of that group pass.

### The style of the following paragraph, in ODT

[craft-libs-0.22-next-style.patch](craft-libs-0.22-next-style.patch) changes only craft-odf.
Apply it after the ones above. Upstream writes `style:next-style-name="Standard"` for every
built-in style and nothing for the others, and does not read it, so Leaf refused to save half
of 5,000 public documents as ODT. The patch writes and reads it. A style that only another
one names as its next is written and read too, so that no name is left without its style.

### Leaving a style's list with level 12, in DOCX

[craft-libs-0.22-no-list.patch](craft-libs-0.22-no-list.patch) changes only craft-docx, on top
of the linked pictures patch. `w:numId="0"` takes a paragraph out of its style's list, and Word
writes it with `w:ilvl="12"`; upstream ignores the pair because no list has that level, and the
paragraph shows a number it does not have.

### Drawings that were missing, covered or cut, in DOCX

[craft-libs-0.22-drawings.patch](craft-libs-0.22-drawings.patch) changes only craft-docx, on top
of the ones above, in how four things are read:

- The `z-index` of a VML object is its stacking order. Upstream leaves it out, so an older text
  box over a picture was drawn under it. OLE objects are left as they were.
- A path without `a:close` is filled when its shape has no outline.
- The picture that fills a drawing canvas's background becomes its lowest member. It is saved as
  a picture in the canvas, not as its background.
- WordArt from Word 2007 or older gets a size at which its longest line fits, instead of only its
  height, so its text isn't cut.

### Patterned shading, in DOCX

[craft-libs-0.22-patterned-shading.patch](craft-libs-0.22-patterned-shading.patch) changes only
craft-docx, on top of the ones above. It is storytold/craft-libs#1882, by dpkruse: shading with a
percentage pattern (`pct10`, `solid`) is read as the color it averages to, as Word's PDF shows it;
upstream takes only its fill, so a gray heading could come out white. It is saved as that color.

### Several indexes in one document

[craft-libs-0.22-several-indexes.patch](craft-libs-0.22-several-indexes.patch) changes craft-docx and
craft-odf, on top of the ones above. A second table of contents under its own title was read as the
engine's table, whose entries only the first gets back inside its field on saving; it now stays a
field around its entries. An index that starts right after another isn't taken as its entries.

### The empty line below an index

[craft-libs-0.22-index-end.patch](craft-libs-0.22-index-end.patch) changes craft-docx, on top of the
one above. Word ends an automatic index with a paragraph that only holds the end of the field, and
shows it as an empty line. Opening joined it to the last entry, so everything below went up a line.
It stays now as an empty paragraph; the field still ends with the last entry.

### Lists that say nothing about their indents

[craft-libs-0.22-list-indents.patch](craft-libs-0.22-list-indents.patch) changes craft-wordmodel,
craft-docx, craft-doc-binary and craft-flow, on top of the ones above. A list level without `w:ind`
leaves its paragraphs their style's indents. Opening took that for an indent of zero, and saving
wrote the zero, so in Word the list moved to the margin too. The level now records which of the two
it doesn't say (`unsaid`, a field the engine's `doc` crate has too: change both together), and they
aren't written. An ODT list has a place of its own, so there the paragraph gets its style's indent.
storytold/craft-libs#4850 is open for the reading and saving half.

### Text frames that leave something to their style

[craft-libs-0.22-style-frames.patch](craft-libs-0.22-style-frames.patch) changes craft-docx, on top of
the ones above. Word writes in a paragraph's `w:framePr` only what differs from its style's, and in a
style's only what differs from the one it is based on. The rest was read as the format's defaults,
which are measured from the corner of the page: the entries of a framed table of contents were drawn
there, over each other. An offset takes the place of the style's alignment along the same axis, and
a height that of its height and rule. Saving writes the whole frame,
with what is zero or automatic too: the style would fill it in.

### Pictures, their looks and what goes with them

[craft-libs-0.22-kept-pictures.patch](craft-libs-0.22-kept-pictures.patch) changes craft-docx and
craft-wordmodel (and one line of craft-doc-binary), on top of the ones above. These things of a Word
document were dropped on opening:

- Its color changes (a color made see-through, gray, two colors, black and white), also those of older
  VML pictures.
- Its shadow and glow. The soft edge was read and written already, but the engine's model had no
  place for it. The color of an effect can now be one of the theme's, in shapes too.
- The file behind a floating picture, a `w:pict` with an `o:OLEObject`: only those in the line stayed.
  Such a picture keeps its markup, with the place and wrapping it has when it is saved.
- The pictures that lists use as bullets (`w:numPicBullet`). Changing the bullet drops its picture.
- The shadow of older VML shapes and WordArt. Shapes are saved with it as DrawingML.

The engine's `doc` crate has the same fields (`PicFx`, `Level::picture`) and draws them: change both
together. storytold/craft-libs#10335 is open for the shadow and glow of pictures, and
storytold/craft-libs#11067 for picture bullets.

### Pattern fills and 3D looks

[craft-libs-0.22-pattern-fills.patch](craft-libs-0.22-pattern-fills.patch) changes craft-docx and
craft-wordmodel, on top of the ones above. A shape filled with a pattern (`a:pattFill`) was read as its
foreground color alone, and saved so. It is a kind of `Fill` now, with its name and two colors. The 3D
look of a picture or shape (`a:scene3d` and `a:sp3d`: bevels, light and camera) was dropped; it is kept
as markup, up to 4 kB, and written back. The engine's `doc` crate has the same fields and draws the
patterns, but not the 3D looks: change both together.

### Preset shapes, older drawings and shading taken off

[craft-libs-0.22-preset-shapes.patch](craft-libs-0.22-preset-shapes.patch) changes craft-docx,
craft-wordmodel and craft-doc-binary, on top of the ones above:

- A shape that the model has no kind for (a cloud, a callout, a hexagon) was read as a rectangle and
  saved so. Its outline is now built by craft-drawingml from the preset and its adjustments, in DOCX,
  VML and DOC; its text goes in the area the preset gives it, and the preset is written back.
- Each path of a freeform keeps whether it is filled and outlined, and holes stay holes.
- The lines of DOC files have their arrowheads and dashes, and their text boxes their margins and
  alignment. The dashes of VML outlines are read too.
- Groups of VML that count in units finer than 1/14,400 of their size had their members cut to that
  number, and piled up in a corner. The empty shape that keeps the room of a drawing in line with text
  was dropped, in VML and DOC, so the text went under the drawing.
- Shading said to be none was the same as not said, so the one of the style came back.

### Charts as the document asks for them

[craft-libs-0.22-charts.patch](craft-libs-0.22-charts.patch) changes only the chart reader of
craft-docx (`src/read/chart`), on top of the ones above. Every chart had the same small letter, no
title style and one place for each part. Now:

- Letters, titles, labels, legends, axes and the plot take the size, color, place and angle of the
  file, and Word's own when it says none. Long names wrap or turn instead of running into each other.
- Data labels show the value, the share, the category or their own text, each point's included.
- Axes can be reversed, cross where the file says and carry tick marks and minor gridlines. A data
  table is drawn under the plot.
- A line or area over columns is drawn, on its own scale if it has one. Slices can be pulled out.
- Bar, line, area and pie charts in 3D are drawn flat; before, an empty box took their place.

The saved chart is the original's, as before. Pattern and gradient fills, and the shapes a user draws
on a chart, are not read. storytold/craft-libs#3651, open, covers part of this: drop ours when an
upgrade brings it.

craft-doc-binary depends on craft-docx since this patch, for the table of shape numbers. The engine's
`doc` crate has the same fields and draws them: change both together.

### Shapes filled with a picture, and text boxes with pictures in them

[craft-libs-0.22-picture-fills.patch](craft-libs-0.22-picture-fills.patch) changes craft-docx, on top of
the ones above. A text box filled with a picture was read as that picture alone, and an older (VML) text
box as the first picture in its text, so the rest of its text was neither shown nor saved. Now:

- A text box filled with a picture is a group of the picture and the text box over it. With nothing
  written in it, it is still that picture, cut as `a:fillRect` says.
- In a group, a shape's picture fill goes under it as a member of its own, as a canvas's background
  does. Word's own covers have one. A shape that isn't a rectangle shows the whole picture.
- Only a VML shape's own `v:imagedata` makes it a picture.

### The text of macro buttons

[craft-libs-0.22-macro-buttons.patch](craft-libs-0.22-macro-buttons.patch) changes craft-wordmodel and
craft-docx, on top of the ones above. A `MACROBUTTON` field shows the text in its own code ("Click here
to type" in many letter templates) and has no result, so nothing was shown. That text is its result now;
the code is saved as it was.

### Size of ink drawn in Word

[craft-libs-0.22-ink-size.patch](craft-libs-0.22-ink-size.patch) changes craft-docx, on top of the
ones above. Ink is drawn from the picture Word keeps beside it, which is larger than the frame of
the strokes by the width of the pen. It was squeezed into that frame, so a dot vanished, and saving
wrote the squeezed size. The picture now keeps its own size and place, also in groups.

### Drop cap in a short paragraph

[craft-libs-0.22-short-drop-cap.patch](craft-libs-0.22-short-drop-cap.patch) changes craft-docx, on
top of the ones above. Word keeps the letter in a paragraph of its own before the one it starts. A
paragraph of up to 16 letters that had already been put together was taken for that letter again,
and swallowed the next paragraph. Saving also dropped the drop cap of a paragraph of one letter.
The letter and its text are joined also when custom XML stands around either of them.

### Space between table cells, in DOCX

[craft-libs-0.22-cell-spacing.patch](craft-libs-0.22-cell-spacing.patch) changes craft-docx and
craft-wordmodel. The space between the cells of a table (`w:tblCellSpacing`), text fitted to its
cell and frames that may not overlap were dropped on opening. It is storytold/craft-libs#1486 on
top of the patches above, plus the space that Word writes in every row and in table styles. The
engine has the same fields in its `doc` crate and lays the space out: change both together.

### Columns as Word laid them out

[craft-libs-0.22-laid-columns.patch](craft-libs-0.22-laid-columns.patch) changes craft-docx,
craft-wordmodel and craft-doc-binary. **Apply it after all the others.** Word saves in a table's
grid the columns of its last layout, autofit included. `CellProps::laid` says so of each cell, and
the engine keeps those columns; it has the same field and `Table::is_laid` in its `doc` crate:
change both together.

- DOCX: only in files that name Microsoft's application and count some words. Libraries that
  start from an empty file of Word's write any grid.
- DOC: every table.
- `leaf:laid` on `w:tblPr`, and `leaf:laid="0"` on the `w:tcPr` of the cells changed since, keep it
  when Leaf saves. It is in the namespace of `leaf:words`; Word may drop it.

### Word documents in ODT

[craft-libs-0.22-word-odt.patch](craft-libs-0.22-word-odt.patch) changes craft-flow and craft-odf.
**Apply it last.** It writes in OpenDocument's own terms what Word documents have, so that other
applications show it. What the format has no form for isn't here: the engine writes it in a copy
of the document inside the file ("Copy inside an ODT" in
[UPDATING_WORDCRAFT](../UPDATING_WORDCRAFT.md#engine-changes-carried-by-leaf)).

- Lists: bullets of symbol fonts as the character they show, the label's own look, and what follows
  it.
- Column breaks inside a paragraph, page breaks at its end, and continuous sections with their own
  columns and margins.
- Floating tables, in a frame of the next paragraph; the place of a table's left edge, the borders
  that neighboring cells share and the end of rows shorter than their table.
- Content controls, and the check boxes of older forms.
- The document's default look in the Standard style, headings 7 to 9, automatic spacing, and
  pictures cropped at their own density.

Its tests are in `tests_more/word_documents.rs`. Nothing of it has been proposed upstream yet.

### Formatting of older Word files

[craft-libs-0.22-doc-formatting.patch](craft-libs-0.22-doc-formatting.patch) changes
craft-doc-binary, craft-docx and craft-wordmodel. **Apply it after the laid columns patch.** The DOC
reader skipped much of what a file says, so it was lost on opening. Now it reads:

- Tables: their place, cell margins, floating tables and tables inside cells. The mark of a cell
  ends a paragraph also when it is empty, so the last line of a cell and the size of an empty
  one stay. Only the current mark (`sprmTFCantSplit`) keeps a row on one page: Word ignores the
  one of Word 97 alone.
- Paragraphs: shading, text frames (page numbers, mostly), automatic and contextual spacing, widow
  control, hyphenation, direction, and *off* where the style says *on*.
- Text: a toggle that inverts the paragraph's style, which came out bold where a bold style is
  turned off (the style was only known at the paragraph's end); language, no proofing, shading, border, double strikethrough, underline color and the
  complex script properties.
- Sections: space between columns, columns of their own widths, and page borders.
- Settings, from the `Dop`: default tab stops, headers of even pages, mirrored margins, hyphenation,
  tracked changes and the space between paragraphs.

`Settings::split_page_break_mark` is `w:splitPgBreakAndParaMark`, read and written in DOCX and on for
every DOC. The engine has the same field in its `doc` crate and lays it out: change both together.
Its tests are in craft-doc-binary's `tests/formatting.rs`. Not proposed upstream yet.

With all sixteen patches applied to a craft-libs checkout, craft-odf and craft-flow pass
upstream's tests, and craft-docx fails only the four listed under linked pictures.

[craft-libs-0.22-doc-unread.patch](craft-libs-0.22-doc-unread.patch) changes craft-doc-binary.
**Apply it after the ones above.** The documents it reads are the same: `unread` counts what the reader leaves out
of a DOC (freely drawn shapes, WordArt, effects, comments, the data of form fields, embedded files and, in
Word 6.0/95 files, everything but the main text), so that Leaf can say so on opening.

### Comments and custom note marks in DOC files

[craft-libs-0.22-doc-comments.patch](craft-libs-0.22-doc-comments.patch) changes craft-doc-binary, on
top of all the others. The comments of a DOC file were not read; now they are, with their author,
initials, date, place and the comment they answer. Word 6 and 95 files still lose theirs. A footnote or
endnote with a mark of its own (an asterisk, a symbol, a number somebody typed) was dropped with its
text; the mark is now the note's. A field
keeps the formatting of what it shows, which was lost; it takes the macro buttons patch.
`formatting_runs_break_where_the_chpx_changes` expected the lost formatting, so its expected runs changed.

### Exact margins, objects behind the text and older WordArt

[craft-libs-0.22-exact-margins.patch](craft-libs-0.22-exact-margins.patch) changes craft-docx,
craft-wordmodel and craft-odf, on top of all the others. A negative top or bottom margin is exact (the header
or footer overlaps the text instead of pushing it); its sign was dropped on reading, and so on saving.
ODT has no such margin and gets its size. An object that the text wraps around can be behind the others
(`Float::behind`), which was lost too; it goes with the engine's `Float::is_under`. The letters of older
WordArt have the outline of their shape, and inside a group they are sized to the group's own box. Older pictures have their outline (`stroked`).

### Drawings of DOC files, and what is drawn over a chart

[craft-libs-0.22-doc-drawings.patch](craft-libs-0.22-doc-drawings.patch) changes craft-doc-binary and
craft-docx, on top of all the others. Shapes drawn point by point (`msosptNotPrimitive`) have their
outline instead of a rectangle; WordArt is read as its letters, and the one of Word's Watermark command as
the document's watermark; each object keeps its place above or below the others. Both readers share the
code that builds them (`drawn_geom`, `WordArt`). The length of some arrays of a shape's properties leaves
out their header, which lost the properties after them. Text boxes, lines and pictures drawn by hand over
a chart (`c:userShapes`) are drawn with it; they were only kept on saving.

### Formatting, forms and notes of DOC files

[craft-libs-0.22-doc-formatting.patch](craft-libs-0.22-doc-formatting.patch) changes craft-doc-binary and
craft-docx, on top of all the others. In DOC files it reads:

- Lists and frames that come from the paragraph's style, and styles whose names differ only in capitals. A list level without text
  shows nothing instead of a bullet, and a frame without size or place is none.
- The borders of cells (`brc80`, `brc`), solid automatic shading, turned and fitted text, no wrap, hidden
  end marks and the space between cells.
- The highlighter's colours and the underlines in their right order.
- Form fields (`form.rs`): check boxes, text and drop-down lists, as Word's own fields.
- The number at the start of each note and the formatting of note marks, the place, format and start of
  the numbers, and no empty note after the last one.
- The ends of bookmarks by their number (`ibkl`), not by their order.
- Cropped pictures in the text, objects behind the text, gradients, picture fills and the page's colour.

Its writer writes the same. In craft-docx, a frame without size or place cancels the one of the style
(`without_frame`), and VML gradients have their direction and shades (`mso_gradient`).

### Page borders, text over links and table rows

[craft-libs-0.22-borders-and-links.patch](craft-libs-0.22-borders-and-links.patch) changes craft-doc-binary,
craft-docx and craft-wordmodel, on top of all the others; it goes with two engine commits (page borders, and
hyperlinks): change them together.

- Page borders keep where they are measured from, the pages they are on and whether they lie behind the
  text, and the document whether they surround the header and footer. Saving always said "from the text",
  which moved them in Word. DOC files have them too.
- The shadow of a paragraph's box, and in DOC files outline, shadow and relief of the letters and the
  alignment of the text in its line.
- The text shown over a link written as a field (`hyperlink_field`), in DOCX and DOC.
- Text boxes that don't wrap their text (`no_wrap`), and the sections of a DOC that stay open in a form.
- Tables of DOC files: the preferred width and whether the columns fit their text, and rows whose edges
  differ by a little, or that go past the others, stay in their column (`align_rows`). A bullet keeps the
  character of its own symbol font.

### Word's sources and bibliography

[craft-libs-0.22-word-sources.patch](craft-libs-0.22-word-sources.patch) changes craft-docx, on top of all
the others. The model holds some fields of a source; saving lost the rest (`b:Institution`,
`b:InternetSiteTitle`, `b:ThesisType`, `b:Guid`, a book's author…). The reader now keeps them in
`Document::passthrough`, as the other parts it has no model for, and the writer puts back whole each source
that hasn't changed, and what it doesn't know of the ones that have. The name of the style stays while the
style is the same. Sources added to a document whose store is empty, as Word leaves it, take its place.

`BIBLIOGRAPHY`, `INDEX` and `TOA` fields are read around their entries, as tables of contents are. The
entries were left outside an empty field, so updating it in Word wrote the whole list again above them.

### Styles of DOC files and turned text

[craft-libs-0.22-styles-and-turned-text.patch](craft-libs-0.22-styles-and-turned-text.patch) changes
craft-doc-binary, craft-docx and craft-wordmodel, on top of all the others; it goes with the engine commit on
text that doesn't turn with its shape: change them together.

- The styles of Word in a DOC file have the names and identifiers of a DOCX (`style_ids.rs`), and every style
  keeps the next one, the linked one, its priority and whether it is hidden, locked or in the gallery.
- Pieces of a group turned on their side take the size and place the file gives them already turned
  (`on_its_side`).
- Text that stays upright when its shape turns (`upright`), in DOCX, VML and DOC files. VML and DOC say it only
  in the copy of the drawing Word keeps beside them (`o:gfxdata`, `metroBlob`).

### Embedded files, controls and shadows of DOC files

[craft-libs-0.22-doc-objects.patch](craft-libs-0.22-doc-objects.patch) changes craft-doc-binary, on top of
all the above.

- The file, equation or control that an `EMBED` or `CONTROL` field names in the `ObjectPool` is kept with its
  picture as a DOCX keeps it: the `w:object` and its parts (`ole.rs`). The storage goes whole, without the
  copies Word keeps to print it; a file of Office 2007 or later goes as it is. Links stay out.
- Form fields saved by Word 97, with texts of one byte a character (`form.rs`).
- Shadows of shapes and WordArt, as craft-docx reads them from VML. Shadows of pictures stay out.
- `unread` no longer counts what is kept, nor an object that the file itself lacks.

### List numbers of DOC files and WordArt

[craft-libs-0.22-list-numbers-and-wordart.patch](craft-libs-0.22-list-numbers-and-wordart.patch) changes
craft-doc-binary, craft-docx and craft-wordmodel, on top of all
the above; it goes with the engine commits on
the text after a list number and on WordArt: change them together.

- What follows a number made in Word 6 (`w:legacy`): its least distance and its width, in DOC and DOCX.
- The tab stop a DOC list level gives its number (`number_tab`), which was lost.
- The letters of old WordArt (VML and DOC) take nothing from the document's default style, such as an indent
  that cut a word in two. One filled with a pattern has the colour between the pattern's two.
- The character styles of DOC text (`sprmCIstd`: links, strong, emphasis, the author's own) were dropped
  (`run_props`). The links of a contents table are plain in DOC too, as the DOCX reader already had it: that
  rule is now `Document::unstyle_toc_links`.

### Outlines of DOC shapes that older versions don't have

[craft-libs-0.22-doc-outlines.patch](craft-libs-0.22-doc-outlines.patch) changes craft-doc-binary, on top of
all the above. Word saves a shape with no legacy type, such as a six-pointed star, as type 100 with its points; it was
drawn as a rectangle. It is now read as the shapes of no type are (`draw`).

### Argentine Spanish

[craft-libs-0.22-argentine-spanish.patch](craft-libs-0.22-argentine-spanish.patch) changes craft-proof and
touches none of the other crates. Text in `es-AR` shared the entry of Latin America, which looks for
`es_MX` before `es_AR`, so the Mexican dictionary marked "tenés" or "decime" as mistakes. It is a variety of
its own now (`ProofLang::EsAr`): `es_AR` first, then Uruguay's, Latin America's and the generic ones, with the
`vos` forms Uruguay already had. To reproduce, copy `src`, `data`, `build.rs`, `build_packs.rs` and `README.md`
of `crates/proof` at the same revision to `vendor/craft-proof`. Upstream's tests pass with it applied; one
expected the Mexican dictionary for `es-AR`, and now expects its own. Not proposed upstream yet.

### Sides of boxes, old shapes and WordArt in line

[craft-libs-0.22-box-sides-and-old-shapes.patch](craft-libs-0.22-box-sides-and-old-shapes.patch) changes
craft-doc-binary, craft-docx and craft-wordmodel, on top of
all the above.

- A side of a box that a paragraph doesn't say comes from its style, as in Word (`take_box_sides_of_styles`).
  A side taken off is written as `nil`, or it would come back from the style on reopening.
- List number 0 in a DOC paragraph also takes off the indents of its style's list.
- The handles of old shapes (VML `adj` and `arcsize`, DOC properties 0x147 to 0x14A) give them their
  proportions (`legacy_handles`).
- The paragraph that closes each text box of a DOC isn't the document's (`guarded_story_blocks`).
- WordArt in line with the text of a DOC was lost with its words (`finish_inline_art`). Its lines are centred
  unless the file says otherwise (`WordArt::align`).
- Pictures of a DOC keep what was done to their colours: grey, black and white, brightness, contrast and the
  colour made see-through (`Props::picture_effects`).
- VML and DOC turn a shape first and mirror it after, DrawingML the other way round: mirrored one way, the
  angle changes sign (`Spin::from_vml`). Word's own files say so, where they keep a shape in both forms.

### RTF without losses, and ODT of other programs

[craft-libs-0.22-rtf-and-odt-of-others.patch](craft-libs-0.22-rtf-and-odt-of-others.patch) changes craft-rtf,
craft-flow, craft-odf and craft-doc-binary, **after all the others**. For craft-rtf, first copy `src`, `tests` and
`README.md` of `crates/rtf` at the same revision to `vendor/craft-rtf`.

- craft-rtf writes the whole document model (`save.rs`, `looks.rs`, `save_shape.rs`, `object.rs`, `lists.rs`) and
  reads it back (`sheet.rs`, `more.rs`, `word.rs`). Each run and paragraph states all its formatting, as Word
  does, always with its font and size: that tells the reader to keep the style and only what differs from it.
  Shapes go through the reader of craft-doc-binary, as their properties have the same names (`art.rs`).
  `unread` counts what was read past, for Leaf's warning.
- craft-odf puts the field of an index around its entries and leaves its title outside, as DOCX does. Entries
  made by another program then stay as they are until someone updates the index. Two upstream tests expected the
  earlier place and were changed on purpose.
- Boxes inside boxes, comments in boxes and notes (they go to the paragraph that holds the box), deleted tables,
  pictures, notes and fields, measure lines, captions, and the form fields and lists of LibreOffice.
- craft-flow lost the right-to-left mark of runs that have other formatting too; it is kept now.

## Historical: WordCraft 0.17.0

Upstream: https://github.com/storytold/wordcraft at
`5574b32600aa7d782c64f5a6c6bb24696152220d`, crate wordcraft-formats 0.17.0
(MIT OR Apache-2.0). The complete formats crate was recopied from that revision;
its licenses are retained. Engine, document, layout and rendering crates are
unmodified upstream dependencies at the same revision.

The 0.14 patches below were already historical and **not** applied to that tree.
Their replacements were the smaller source delta in
[wordcraft-formats-0.17-compat.patch](wordcraft-formats-0.17-compat.patch).
The standalone Cargo manifest resolves upstream workspace dependencies at the
same WordCraft revision and preserves their ranges/features, including the new
ODT crypto dependencies. It is recorded separately from the source patch.

To reproduce: copy `crates/formats` at the revision above, copy LICENSE-MIT and
LICENSE-APACHE from the repository root, generate the standalone manifest, and
run `patch -p1 < ../../patches/wordcraft-formats-0.16-compat.patch` from the vendor
crate. No unrelated importer/exporter or engine code is patched.

The residual compatibility changes preserve:

- Editable header/footer links, disabled variants and otherwise unreferenced
  parts. ODF master pages receive the inherited content; link metadata is only
  restored if the exported copy still agrees with its predecessor. Independently
  edited content stays independent; duplicate parts alone are discarded.
- Writer-compatible dynamic header/footer reservations, standard geometry taking
  priority over stale cached distances, and exceptional overlapping nominal
  margins. Ordinary geometry uses standard ODF properties.
- No Proof overrides and the original language of unchecked text. Standard
  `fo:language="zxx"` interoperates with ODF readers; supplemental metadata retains
  the language for re-enabling review and accepts files from earlier Leaf releases.

WordCraft 0.16 now supplies the other original preservation work, including page
parts with tables/images and native page fields. The existing small regressions
remain enabled. Additional tests check retained ODT objects, custom column widths,
bookmark ranges and comment replies. Guarded features are listed in
[the integration review](../docs/WORDCRAFT_016_REVIEW.md); do not infer complete
ODF parity from these targeted checks.

## Historical delta for WordCraft 0.14.0

# Isolated WordCraft formats compatibility patch

Upstream: https://github.com/storytold/wordcraft at 5cd53f184aab11def13b7fced18727159b9bc96a, crate wordcraft-formats 0.14.0 (MIT OR Apache-2.0).

Cargo overrides only this crate with vendor/wordcraft-formats. The snapshot retains upstream source and license notices; the ODT exporter/importer, the common flow adapter for page fields and the standalone Cargo manifest differ. All other engine crates stay on the existing Git revision. This is an explicit exception to the earlier unmodified-engine state, justified by confirmed ODT data loss. It fixes all engine save paths, including autosave, without replacing the engine's atomic save or session bookkeeping.

wordcraft-formats-odt.patch records the exporter change. Cargo.toml expands inherited workspace version, license and dependencies into a standalone manifest with the same pinned doc/geom sources and dependency ranges. The standalone manifest follows upstream dependencies, including wordcraft-metafile in 0.14.0.

On an engine update: compare the upstream ODT implementation first. If fixed upstream, remove the Cargo patch and vendor snapshot, regenerate Cargo.lock, and run tests/odt_preservation.rs plus the affected corpus cases. Otherwise recopy this crate at the new fixed revision, reapply/review the four compatibility patches, regenerate the standalone manifest/lock and validate. Never silently keep a vendor snapshot from a different engine revision.

The exporter shares one Writer across body and page parts so automatic-style and picture identifiers cannot collide. Both XML style scopes receive those definitions. Page parts include nested tables and picture resources. The ODT-only export view disables the common flow model's visual-header heuristic; actual RowProps.header flags remain. Other format converters are unchanged.

Unused imported header/footer stories are retained in unreferenced master pages. The initial patch retained disabled first/even content there without enabling those modes; alpha.10 additionally preserves its disabled-slot association. This is a targeted preservation fix, not full ODF page-style support.


## Automatic page fields — alpha.9

`wordcraft-formats-page-fields.patch` preserves unlocked PAGE and NUMPAGES fields with plain instructions. The flow adapter keeps the cached result and a small field marker, ODT writes standard text:page-number / text:page-count elements, and import reconstructs field objects with their formatting. Adjacent fields remain separate. Other converters continue to export the cached result through their existing text path. Locked fields, visible field codes and instructions with switches keep the earlier fallback behavior; this does not claim general ODF field support.

Run `cargo test --locked --test header_footer --test odt_preservation` after reapplying/removing these patches. The root tests exercise both DOCX and ODT through the engine IO boundary. No dependency revision or renderer changes are needed.

## Section options and text languages — alpha.10

Apply wordcraft-formats-properties-language.patch after the existing two patches. Standard ODF language attributes and page number formats preserve the selected text language and numbering. Inactive first/even parts remain attached without enabling their modes. Leaf extension attributes retain original unchecked-text languages, exact engine header/footer distances and per-variant section-link masks. Standard header/footer content is still exported for other editors; another editor can ignore or strip the additional attributes. This is not a promise of exact geometry or link semantics across every ODF application. No new engine revision or runtime library is introduced.

Import restores a link only when the exported copy matches its predecessor, and discards only those redundant copies, to avoid accumulating duplicate parts over repeated saves. Changed external content stays independent. Run page_options, proofing, header_footer and odt_preservation root tests after updates, including repeated roundtrips. The common flow model now carries language/no-proof metadata; unsupported foreign formats continue through their existing exporters.

## Standard ODF header/footer geometry — alpha.11

Apply `wordcraft-formats-standard-geometry.patch` fourth, after all three earlier
patches. ODF page margins measure to the outside of the header/footer; WordCraft
stores body margins plus separate page-edge distances. Export writes standard
header/footer reservations and dynamic spacing; import reads active master-page
reservations, including independent Writer ODT files. Stale private distance and
number-format attributes cannot override supported standard properties changed
by another editor. No layout engine, renderer or dependency revision changes.

Normal header/footer positions and body margins no longer depend on Leaf
attributes. Distances for inactive headers and overlapping nominal body margins
still need supplemental metadata; exotic numbering and section links retain
their earlier limitations. This does not implement every ODF border, padding,
fixed-height or non-dynamic-spacing layout rule.

Run `cargo test --locked --test odt_geometry --test page_options --test proofing
--test header_footer --test odt_preservation`. The tiny synthetic ODT fixtures
include standard-only geometry, inactive parts and stale extension values.
The optional `interop-audit.yml` workflow performs independent Writer edits and
standard-only reopens; it is not required on every release.

## WordCraft 0.14.0 upgrade — alpha.21

The formats source was recopied from v0.14.0, commit
`5cd53f184aab11def13b7fced18727159b9bc96a`. All four patches above apply cleanly,
in the documented order; their ODT changes are still absent upstream. The
standalone manifest now includes upstream's wordcraft-metafile dependency.
The lock diff changes only WordCraft packages (0.12.0 to 0.14.0), with the same
Rust 1.95 minimum and craft-libs PDF revision. The 141 Leaf Rust tests pass,
including ODT properties/geometry, fields, DOCX preservation and history.
