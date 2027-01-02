# Updating the WordCraft base

Leaf consumes WordCraft crates at a pinned git revision of its own branch: an upstream
release plus the few engine changes listed below. Frontend changes belong in Leaf;
proposed engine/render optimizations belong upstream. An engine
upgrade is a separate, explicitly authorized task, not part of routine cleanup.

## Current boundary

- Engine/doc/render: `d090c64035f2e0c8f77b42c09c81ee8000c9e166` of
  [frandavid100/wordcraft](https://github.com/frandavid100/wordcraft/tree/leaf/0.22.0), in
  [Cargo.toml](Cargo.toml). Based on upstream 0.22.0, `e059dd7ec2d5477a367195d7789ad085a39a8368`.
- PDF backend patch: the craft-libs revision declared in Cargo.toml.
- Existing compatibility exception: [vendor/craft-odf](vendor/craft-odf) and
  [vendor/craft-flow](vendor/craft-flow), snapshots of the same craft-libs revision
  with a residual ODT compatibility delta documented in
  [patches/README.md](patches/README.md), plus [vendor/craft-docx](vendor/craft-docx) and
  [vendor/craft-wordmodel](vendor/craft-wordmodel), which carry picture outlines and
  words-only underlining to and from DOCX, and [vendor/craft-doc-binary](vendor/craft-doc-binary),
  which reads the tables of older Word files, and [vendor/craft-proof](vendor/craft-proof),
  which checks Argentine Spanish with its own dictionary.
- Notices to ship with every package: [vendor/licenses](vendor/licenses).
- GTK lives in [src/gnome](src/gnome); the top-level [src library](src/lib.rs)
  contains GTK-independent adapters. [Architecture](docs/ARCHITECTURE.md) maps each feature.

WordCraft Language data is pinned in `craft-i18n.rev`. Run
`bash tools/prepare-language-data.sh`, then export `CRAFT_I18N_DIR` to the reported
absolute path and `CRAFT_I18N_REQUIRED=1` before building. Advance this pin with
the release and retain its embedded license texts.

The source of truth is Session/Document. Public commands own mutation, protection,
dirty state and history; DocLayout owns geometry. Leaf controls native input,
views, caching, worker/dialog lifecycle and when to request those public APIs.
Do not introduce a second editable model or patch the engine for UI convenience.

## Engine changes carried by Leaf

Branch `leaf/<version>` of the fork starts at the upstream release tag and adds one commit
per Leaf issue, with its tests. Never force-push it: released versions pin its commits.

| Commit | Origin | Effect | Leaf's own check |
| --- | --- | --- | --- |
| Leaf #1 | [storytold/wordcraft#5891](https://github.com/storytold/wordcraft/pull/5891) | Text running on into a column of another width is broken again for that width. | `tests/engine_changes.rs` |
| Several indexes | Own, not proposed upstream yet | Every table of contents and of figures is updated in its own field, from its own instruction; locked ones keep their entries; `references.toc` with `add` inserts another. | `tests/engine_changes.rs`, `tests/toc_import.rs` |
| Low balanced columns | Own, not proposed upstream yet | Balanced columns of different widths end as high as the wide one allows, so a title stays beside a logo in the narrow one. | `tests/engine_changes.rs` |
| Objects placed in a header or a cell | [storytold/wordcraft#6489](https://github.com/storytold/wordcraft/pull/6489), extended to cells | A header's text goes around an object placed on the page wherever its anchor is. An object inside a table cell set down from the page starts at the cell's top. | `tests/engine_changes.rs` |
| Text after an imported index | Own | Text after the end of an imported table of contents keeps its paragraph's formatting. | Engine: `crates/engine/src/tests.rs` |
| Leaf #99 | [storytold/wordcraft#5935](https://github.com/storytold/wordcraft/pull/5935) | Table rows leave room for the footnotes they cite. | `tests/engine_changes.rs` |
| Leaf #277 | [storytold/wordcraft#6251](https://github.com/storytold/wordcraft/pull/6251), extended | `table.joinNext`. Leaf's version also joins automatically sized tables whose columns hold their contents: every table Leaf inserts is one, and fixed ones whose width is a share of the page, as ODT tables are read. | `tests/engine_changes.rs` |
| Leaf #267 | Geometry from [storytold/wordcraft#5564](https://github.com/storytold/wordcraft/pull/5564) | Picture outlines as a property. It goes with the outline patch in `vendor/craft-docx` and `vendor/craft-wordmodel`: change both together. | `tests/image_properties.rs` |
| Leaf #252 | Own | `underlineWords`: an underline of any line that skips the spaces. It goes with the words underline patch in the four vendored crates: change both together. | `tests/words_underline.rs` |
| Section break | [storytold/wordcraft#12425](https://github.com/storytold/wordcraft/pull/12425) | Updating a table of contents keeps the section break that one of its paragraphs carried, and the text after its end. | `tests/real_documents.rs` |
| Missing fonts | [storytold/wordcraft#12427](https://github.com/storytold/wordcraft/pull/12427), with more fonts and each letter's width | A substitute takes the width of each letter, where it was measured, or the average one, and the line height of the Word font it stands in for, and is chosen nearer to it. | `tests/word_fonts.rs` |
| Anchor after a wide picture | [storytold/wordcraft#12426](https://github.com/storytold/wordcraft/pull/12426) | The anchor of a floating object takes no room, so it never starts a line; it sent its object to the next page. | `crates/layout/src/tests/picture_glue.rs`, `tools/real_documents.py` |
| Older form fields | storytold/wordcraft#3778 (engine half, at 6251ce421) | Check boxes, lists and text entries of older Word forms can be read and filled in under forms protection. | `tests/forms.rs` |
| Open sections of a form | Own, not proposed upstream yet | Sections that a protected form leaves unprotected (`w:formProt` off) can be edited. | `tests/forms.rs` |
| Automatic text on dark shading | storytold/wordcraft#3588 | Text of automatic color is white on a dark cell, paragraph or text box, on screen and in PDF. | `tests/real_documents.rs` |
| Each tracked change resolved alone | storytold/wordcraft#5234 (its engine half) and own | `review.accept` and `review.reject` take one entry of `review.changes`, which also lists headers, notes, text boxes, numbering and rows. | `tests/review.rs` |
| Copy inside an ODT | Own | An ODT that can't hold the whole document also carries it in the native format, in `Leaf/`. It is read only while the rest of the file is as Leaf wrote it, so what another application changes always wins. Leaf refuses nothing in ODT because of it. | `tests/odt_saving.rs` |
| Floating table across pages | storytold/wordcraft#2463 | A floating table that doesn't fit beside its paragraph's text runs on across pages. | `tests/engine_changes.rs` |
| Table after a floating table | storytold/wordcraft#3332 | A table in the text starts below the floating table that its first row would meet. | `tests/engine_changes.rs` |
| Floating tables kept apart | storytold/wordcraft#5080, and own rules not proposed upstream yet | Text and floating tables make room for each other; one placed above its paragraph moves whole to the next page, as in the page breaks that Word saved. | `tests/engine_changes.rs` |
| Object as high as the page | Own, not proposed upstream yet | A line whose own floating object fills the page stays on it, instead of leaving with it from page to page. It completes "Floating tables kept apart". | `tests/engine_changes.rs` |
| No LastResort on macOS | Own, not proposed upstream yet | macOS's LastResort font, which draws a box for any character, is not used as a substitute, so an incomplete PDF is reported. | `tests/pdf_missing.rs` on macOS; engine: `crates/fonts/src/fontdb/tests/sysfonts.rs` |
| Floating table taller than a page | Own, not proposed upstream yet | It starts at its own offset on its first page, instead of where the text stands. | `tests/engine_changes.rs` |
| Empty line below a cell's text | Own, not proposed upstream yet | With a hidden end-of-cell mark, the empty last paragraph of a cell only goes when no text is right above it, as in the page breaks that Word saved. | `tests/engine_changes.rs` |
| Space between table cells | Own; storytold/craft-libs#1486 keeps it in the file | Laid out as Word does, each cell with its own borders. It goes with the cell spacing patch in `vendor/craft-docx` and `vendor/craft-wordmodel`: change both together. | `tests/engine_changes.rs` |
| Columns as Word laid them out | Own, not proposed upstream yet | The columns of a table that Word laid out stay as its grid says, even where a word measures wider here, until the cell is edited, its columns are narrowed or other widths are asked for. Text turned in its cell asks for its lines' height, not their length. It goes with the laid columns patch in the vendored crates: change both together. | `tests/engine_changes.rs` |
| British words its dictionary leaves out | Own; the list belongs in storytold/craft-i18n | British and Australian English take *among*, *inquiry*, *yogurt* and some 50 words more, whose dictionaries only have the other spelling. | `tests/proofing.rs` |
| Breaks inside a heading | Own, not proposed upstream yet | A column break in a heading or a caption is a space in the table of contents, lists of figures, references and PDF bookmarks. | `src/navigation.rs` |
| Page break of Word 2003 | Own, not proposed upstream yet | With `w:splitPgBreakAndParaMark`, and in every DOC, the paragraph mark after a page break is an empty line of the new page, and a break that doesn't fit stays at the foot of a full page instead of taking one of its own. With `w:doNotUseHTMLParagraphAutoSpacing`, automatic spacing is a fixed 5 pt. It goes with the DOC formatting patch in the vendored crates: change both together. | `tests/other_formats.rs` and the engine's layout tests |
| Tab stops in the margin | Own, not proposed upstream yet | Before Word 2013 mode, a left tab goes to a stop the paragraph sets past its right indent and its text stays on the line. Default stops there still wrap. | `tests/engine_changes.rs` |
| Cells ending with a table | Own, not proposed upstream yet | The empty paragraph a cell must have after a table inside it takes no line, unless it shows a number, shading or a border. | The engine's layout tests |
| Merged cells over several pages | Own, not proposed upstream yet | The text of a vertically merged cell that doesn't fit the page goes on on the next ones instead of running off the paper. | `tests/engine_changes.rs` |
| Objects after a page break | Own, not proposed upstream yet | An object anchored after a page break in its paragraph is drawn on the new page. | The engine's layout tests |
| Text after a tall picture | Own, not proposed upstream yet | In a cell, text after a picture taller than the page goes on on the next page. | The engine's layout tests |
| Clearing line breaks | Own; storytold/wordcraft#5314 is open for it | The line after a break with `w:clear` starts below the floating objects on that side, and saving keeps the attribute. | `tests/engine_changes.rs` |
| Slightly raised floating tables | Own, not proposed upstream yet | A floating table set up by less than a line moves the text it meets below it. | The engine's layout tests |
| Far East fonts | Own, not proposed upstream yet | Text of MS Gothic, SimSun and the like is 1.3 em tall, and Segoe UI Symbol's has its own height, as in Word, so a line with a check box is taller. | The engine's layout tests |
| Note marks at the end of a line | Own, not proposed upstream yet | A footnote's mark stays on the line of the word before it. | The engine's layout tests |
| Rows kept with the next | Own, not proposed upstream yet | A table row whose first paragraph has Keep with next isn't split where the page ends: it starts the next page with what it is kept with, also when it is the table's last one and when a heading leads to it, and when its first cell starts with another table, whose first paragraph decides. | The engine's layout tests |
| Space above footnotes | Own, not proposed upstream yet | The last paragraph above the footnotes keeps its space after only in Word 2013 mode, as Word does. | The engine's layout tests |
| Room for cell borders | Own, not proposed upstream yet | Every cell of a row leaves the room of the row's thickest border, so forms with labels beside boxed fields are as tall as in Word. | The engine's layout tests |
| Continuous sections on other paper | Own, not proposed upstream yet | A continuous section whose paper has another size or lies the other way starts a page, so wide tables aren't cut. | The engine's layout tests |
| Blank content controls | Own, not proposed upstream yet | When the spaces in a content control run past the edge, its end goes to the next line, so a form's blank cells are as tall as in Word. | The engine's layout tests |
| Headers as tall as the page | Own, not proposed upstream yet | A header that takes more than half of every page no longer pushes the text down; ODT keeps its own rule. | The engine's layout tests |
| Last line of a text box | Own, not proposed upstream yet | The last line of a text box is drawn when its letters fit, even if its line spacing doesn't. | The engine's layout tests |
| Space between two lists | Own, not proposed upstream yet | Automatic spacing is dropped between items of the same list only, also when it is started over; between two lists it stays. | The engine's layout tests |
| Objects at the foot of the paper | Own, not proposed upstream yet | An object that text wraps around and that is placed from its paragraph moves up instead of running off the paper, and when it takes its own line both go to the next page. | The engine's layout tests |
| Rows with Page break before | Own, not proposed upstream yet | A row whose first paragraph has Page break before starts a page, not only a table's first row. | The engine's layout tests |
| Banners in Word 2010 headers | Own, not proposed upstream yet | In a header before Word 2013 mode, an object as wide as the text pushes the body below it, whatever its wrapping. | The engine's layout tests |
| Spacing where a row splits | Own; storytold/wordcraft#11794 is open for it and does more | Where a page ends inside a row, a paragraph's last line stays only with room for the space after it, and a cell that would be left empty takes the whole row to the next page. | The engine's layout tests |
| Border below a split row | Own; storytold/wordcraft#6640 is open for it and does more | Where a page ends inside a row, the table's bottom border is drawn there and needs its room below the lines that stay. | The engine's layout tests |
| Objects wrapped in headers and footers | Own, not proposed upstream yet | Body text goes on beside a floating object of the page's header or footer that reaches it, and tables with no room start below, on every page. Before mode 15, only Tight and Through ones in a header. | The engine's layout tests |
| Long field results | Own; storytold/wordcraft#11701 is open for it and does less | A citation, reference or form field's result breaks into lines between its words like typed text, and the caret goes past it line by line. | The engine's layout tests |
| Lists without indents | Own; it goes with the list indents patch in `vendor/`: change both together | A list level that says nothing about an indent leaves the paragraph its style's; an empty number still tabs to the next stop. | `tests/real_documents.rs`, the engine's layout tests |
| Double and triple borders | Own; storytold/wordcraft#6542 is open for it and does more | They take the room of all their lines and gaps, not of one line. | The engine's layout tests |
| Tables kept together | Own; storytold/wordcraft#7737 is open for a part of it | A heading goes with all the rows its table moves with, a last row can keep with what follows the table, and kept rows taller than a page start on a new one. | The engine's layout tests |
| Text frames | Own; storytold/wordcraft#11698, #12382, #5630 and #2523 are open for parts of it | Paragraphs that share a frame go below each other in it, and body frames anchored to the text stand where they say with the text around them. The frame of a whole table leaves its text in the cells. | The engine's layout tests |
| Looks of pictures and picture bullets | Own; it goes with the kept pictures patch in `vendor/`: change both together. storytold/craft-libs#10335 and storytold/wordcraft#2645 are open for shadows and soft edges, and storytold/craft-libs#11067 for the bullets | Color changes, shadow, glow and soft edges that Word gives a picture are drawn, in PDF files too, and so are the pictures lists use as bullets, as tall as the bullet's font. | `tests/image_properties.rs`, `tests/real_documents.rs`, the engine's render tests |
| Pattern fills and 3D looks | Own; it goes with the pattern fills patch in `vendor/`: change both together | Shapes are filled with Word's preset patterns, in PDF files too. The bevels of pictures and shapes are kept for saving and not drawn. | `tests/image_properties.rs`, `tests/real_documents.rs`, the engine's render and PDF tests |
| Blank page before a section, and the non-breaking hyphen | Own, not proposed yet | An empty paragraph that only closes a section, after a page break, no longer starts a page of its own. A non-breaking hyphen is drawn with the hyphen of its font when the font has none. | The engine's layout tests |
| Layout and drawing of only what a letter changes | Own, not proposed upstream yet | After an edit the layout starts at a checkpoint before it and stops where a page begins as it did; pages are shared (`crates/layout/src/reuse.rs`). `PageDraws` and `render_part` draw only what differs. A laid-out letter takes less than half the memory. | The engine's layout and render tests, `examples/page_updates.rs` |
| Stacking of floating objects | Own | The objects of a page are drawn in the order of the file whatever their paragraphs, and those of a table cell over the cells after it. | `tests/real_documents.rs`; engine: `crates/layout/src/placed.rs` |
| Boxes, turned merges and sections that only close | Own, not proposed upstream yet | A hanging paragraph joins the box before it; turned text in a vertical merge doesn't make its last row taller than the minimum it states; an empty paragraph that only closes a section ignores its page break before; a nested cell split with its outer row keeps its bottom margin. | The engine's layout tests |
| The tab after a list label | Own, not proposed upstream yet | The text after a number or bullet goes to the next left tab stop, never to a right, centre or decimal one. | The engine's layout tests |
| Where page borders go, and shadows of boxes | Own, not proposed upstream yet; it goes with the borders and links patch in `vendor/`: change both together | Page borders are drawn on the pages and from the place (text or paper) their section says, around the header and footer unless the document says otherwise. A paragraph's box can have a shadow. | The engine's layout tests |
| Text over links, and boxes that don't wrap | Own, not proposed upstream yet; it goes with the same patch | A hyperlink keeps the text Word shows over it until it leads elsewhere (`CharProps::set_link`), and a text box whether its text wraps. | `crates/engine/src/tests/paste_links.rs` |
| Floating tables among shaded or contextually spaced paragraphs | Own, not proposed upstream yet | The shading of a paragraph beside a floating table leaves the table's place, where it painted over the cells; and the table is measured from where the next paragraph starts, its contextual spacing counted. | `crates/layout/src/tests.rs`, `a_floating_table_stays_clear_of_the_shading_and_spacing_around_it`. |
| Text that doesn't turn with its shape | Own, not proposed upstream yet; it goes with the styles and turned text patch in `vendor/`: change both together | `TextBody::upright`: the text of a turned or flipped shape stays level, in the room the turned shape takes. Text of a group's piece turned a quarter runs along its side. | `crates/layout/src/tests.rs`, `a_turned_shape_that_keeps_its_text_upright_shows_it_level`, `a_groups_text_box_on_its_side_turns_its_text` |
| List items that only end a section, and boxes around words | Own, not proposed upstream yet | An empty paragraph that only ends a section takes no number (`StyleSheet::counted_list`, used for labels, contents, references and the navigation panel). A border around words makes their line taller. | The engine's document and layout tests |
| Numbers of Word 6 lists, and cleared tab stops | Own, not proposed upstream yet; it goes with the list numbers and WordArt patch in `vendor/`: change both together | The text after a number made in Word 6 starts where the list says (`Level::legacy`), and a tab stop of the list that the paragraph clears doesn't hold it. | `tests/real_documents.rs`, the engine's layout tests |
| WordArt and the text of turned pieces | Own, not proposed upstream yet; it goes with the same patch | WordArt fills its box whatever the size of its letters, and turns with it. The text of a group's piece turns with it at any angle. Pictures in turned text stay upright. | The engine's layout tests |
| Tables in a text frame | Own, not proposed upstream yet | A table whose paragraphs are in a text frame, as Word 97 wrote them, floats where the frame is (`framed_table.rs`), and is saved as a floating table. | The engine's document tests |
| Objects anchored in cells | Own, not proposed upstream yet | One with Layout in table cell off is placed from the page and the text's column. A picture behind the text isn't moved into its cell. | The engine's layout tests, `cell_floats.rs` |
| What pushes the text down, or not | Own, not proposed upstream yet | A table in the header taller than half the page pushes the text down; a picture that tall still doesn't. An object that reaches a little above its paragraph doesn't push it to the next page. A floating table stays on a page with borders. A kept heading needs no room for the page break that ends its page. | The engine's layout tests |
| Old metafiles that came out blank | Own, not proposed upstream yet; the real fix belongs in craft-metafile | `read_metafile` puts two shapes of WMF in order before craft-metafile reads them: one that saves its state before setting its window, and one padded inside an EMF+ picture. Use it instead of `craft_metafile::parse`. | The engine's layout tests |
| Borders of thin and thick lines | Own, not proposed upstream yet | They are drawn as their lines (`Border::bands`), which meet at the corners of a box; they were one line. | The engine's layout tests |
| Boxes and floating tables beside text | Own, not proposed upstream yet | A text box that doesn't wrap its text grows to its width. Floating tables aligned to the left, or that run on to the next page, have the text beside them. | The engine's layout tests |
| Old headers and footers beside their own banner | Own, not proposed upstream yet | In files of Word 2010 and before, the text of a header or footer stays over a banner anchored in it, also with Tight wrapping. | The engine's layout tests |
| Symbols whose font is gone | Own, not proposed upstream yet | A code of a symbol font in a run of another font is an empty box of that font's height, as in Word, not the icon some installed font has there. Monotype Sorts is read as Zapf Dingbats. | `crates/layout/src/tests.rs`, `symbol_codes_without_their_font_are_drawn_as_empty_boxes` |
| Floating tables that share a border | Own, not proposed upstream yet | Two side by side stay so when one reaches into the other by less than a border; the second went to the next page. | `crates/layout/src/tests/floating_tables.rs` |
| Less memory with pictures and fields | Own, not proposed upstream yet | Decoded pictures out of view and the copies made to refresh fields are given back. | The engine's tests; [audit](docs/HOST_PERFORMANCE_AUDIT.md) |
| Old WMF logos upside down | Own, not proposed upstream yet; the real fix belongs in craft-metafile | A WMF without a placeable header whose window grows upwards is played stretched to its picture also when it sets no map mode (`metafile.rs`, `mended`). | `crates/layout/src/metafile.rs`, `a_wmf_whose_window_grows_upwards_is_not_upside_down` |
| Groups and text boxes in a row that splits | Own, not proposed upstream yet | They go whole to one page, with their text, as pictures do. | `crates/layout/src/tests/cell_floats.rs` |
| Text frames anchored to the same text | Own, not proposed upstream yet | One whose text would cover the text of the frame before it goes below it. An empty frame is a background and may lie under the others. | `crates/layout/src/tests/frames.rs` |
| Objects over the text past the side of old pages | Own, not proposed upstream yet | In the layout of .doc files, an object over or under the text placed from its column moves sideways onto the paper, also in headers and footers; in later ones only those text wraps around do, now in headers too. Down the page it stays where it was placed: those are second copies and remains of templates. | `old_documents_keep_an_object_over_the_text_beside_the_edge` and `a_wrapped_object_of_the_header_moves_onto_the_paper` in `crates/layout/src/tests.rs` |
| Notes pasted outside the text | Own, not proposed upstream yet | A note reference pasted into a note, a header or a text box is left out (Leaf #428); a note's own mark goes back into its note. | `crates/engine/src/cmd/references/tests.rs` |
| Shading taken off, and a tall picture beside a box | Own; it goes with the preset shapes patch in `vendor/`: change both together | A text, paragraph or cell that says it has no shading loses the one of its style. A picture taller than its line stands beside a text box instead of below it. | `tests/real_documents.rs`, the engine's document and layout tests |
| Preset shapes | Own; it goes with the preset shapes patch in `vendor/`: change both together | Each path of a freeform is painted as it says, a shape's text stays in the area its geometry gives it, and a shape remembers which preset it is. | `tests/real_documents.rs`, the engine's layout tests |
| Corrections asked for upstream | storytold/wordcraft#12591, #12556 and #12625, as changed after review | A heading made of line breaks alone is no cross-reference target; a tall floating table keeps its place with a header, and leaves room for its footnotes; a page break inside a table row takes the header rows along, and nothing is kept beside that row. | The engine's tests |
| Drawings in line with text of older files | Own, not proposed yet | An object placed from its line or its character goes with it. | `tests/real_documents.rs`, the engine's layout tests |
| Floating tables, wrapped objects and empty paragraphs | Own, not proposed yet | A floating table that doesn't fit goes whole to the next page, also in a section that starts low on its page. An object with the text around it goes to the next page rather than over the text before it. Empty paragraphs keep clear of a table placed on the page. | The engine's layout tests |
| Line separators in the text | Own, not proposed yet | The line and paragraph separators of Unicode, pasted with a text, draw nothing instead of a box. | The engine's fonts tests |
| Shadows without steps | Own, not proposed upstream yet | The shadow and glow of a picture or a shape fade in half-point steps with round corners, on screen and in PDF. See-through pictures, pointed shapes and WordArt letters are blurred by copies side by side. Soft edges fade the same way; a picture with one is drawn once, through a mask. | The engine's render tests |
| Shapes drawn point by point | Own, not proposed upstream yet | They cast their shadow, and the open ones keep their dashes. Their glow and soft edges are still not drawn. | The engine's layout tests |
| East Asian fonts nobody writes in | Own, not proposed upstream yet | The East Asian font of a style is read only when a paragraph has Chinese, Japanese or Korean text, not for accents, curly quotes or page numbers. | The engine's layout tests |
| Leaf #401 | Own, not proposed upstream yet | Links pasted from HTML or RTF get the Hyperlink style; the formatting they bring still wins. | `tests/clipboard217.rs` |
| Pages left empty, and room for pictures | Own, not proposed yet | A kept heading that starts with a page break, and an empty heading that closes a section, leave no empty page. A picture that goes to the next page with its paragraph leaves no empty room behind. An object after a right tab stays on its line when it ends before the edge. A picture in the footer taller than half the page runs off it instead of taking the room of the text. | The engine's layout tests |
| Objects past the foot of the paper | storytold/wordcraft#12626, as changed after review | A turned object, or one whose height is a share of the page, dropped past the foot of the paper stays put by its drawn bounds, also if it is taller than the paper. Left out: the refusal of Move with Text, which in Leaf would only be an error where the switch already moves the picture up to fit. | The engine's object tests |
| Turned text in rows with a minimum height | Page breaks Word saved in real files; contradicts the assumption in storytold/wordcraft#6528 | Turned cell text wraps to the row's minimum height also when its lines don't fit across the column: the row doesn't grow, and the cell cuts off the lines that don't fit. | The engine's turned text tests |
| Pictures over the text before them | Own, not proposed yet | A picture with text only above and below it, moved up from its paragraph over the text before it, stays at its paragraph's top; each layout pass left more empty room above. | The engine's layout tests |
| Wrapped objects on the paper, and behind the others | Own, not proposed yet; the second goes with the exact margins patch in `vendor/`: change both together | An object with the text around it, placed from its column or character, is moved onto the paper sideways too. One marked as behind is drawn under the other objects. | The engine's layout tests, `tests/real_documents.rs` |
| Header objects with square wrapping, mode 14 | Own, not proposed yet | The body keeps clear of them too, as of the tight ones: a table that goes on on the next page starts below the logo, where Word's saved breaks put it. | The engine's layout tests |
| Page breaks after a kept paragraph, and objects placed from the margin | Own, not proposed yet | A kept paragraph needs only the line of the page break after it on its page, so no empty page is left. An object of the body placed from the margin is placed from where the body starts, below a header taller than the margin. | The engine's layout tests |
| Spelling of a paragraph when it is drawn | Own, not proposed yet | A paragraph is checked the first time it is drawn, not when it is laid out, so a long document opens without checking all of it. The marks are the same. | The engine's layout tests |
| Plain text laid out in less time | Own, not proposed yet | Letters that can't join others skip the rules for those that do, and simple text those of East Asian lines. Every page is the same. | The engine's document and layout tests |
| Links and groups on saving | Own, not proposed upstream yet | Saving through a symbolic link writes the file it leads to, and a replaced file keeps its owner and group where the user may set them. | `tests/saving.rs` |

In an upgrade, start `leaf/<new version>` from the new tag, drop what upstream now
includes and cherry-pick the rest. Run the engine's own tests for each commit (layout and
engine suites) and then Leaf's. A new engine change needs the same three things: its own
commit with tests in the branch, a row here and a check in Leaf.

## Authorized upgrade procedure

1. Inspect upstream changes and its MSRV/krilla requirements before choosing a revision.
2. Prepare the Leaf branch as above. Update WordCraft revisions together in Cargo.toml, and craft-libs in Cargo.toml and every
   vendor/craft-*/Cargo.toml, using the craft-libs revision in WordCraft's own Cargo.toml.
3. Recopy the vendored crates from that exact revision and reapply the current compatibility delta
   in the recorded order, or remove changes now fixed upstream. Keep licenses and
   provenance. Never carry an unrelated stale vendored crate across the upgrade.
4. Regenerate Cargo.lock and inspect the dependency diff. Lock newly added crates to the
   versions in WordCraft's Cargo.lock. A revision bump is not presumed source-compatible;
   adapt public API changes on the Leaf side. Commands also reject unknown parameters
   and change defaults at run time: the compiler does not show that, the tests do.
5. Run relevant [tests/build checks](CONTRIBUTING.md), including affected format,
   selection/history and GTK paths. Use small roundtrip reproductions for altered
   import/export behavior. The independent corpus/Writer audits are optional
   when justified, not mandatory for every release.
6. Check recovery/explicit discard, independent tabs, focus, clipboard and async
   completion after closing/replacing a tab. Preserve the invariants below.
7. For an actual release, follow the [release checklist](docs/RELEASE_CHECKLIST.md).
   Update any explicitly pinned native-artifact reuse guard to the newly validated
   source/run; never bypass its source-identity comparison. The annotation CI
   boundary also compares Cargo/vendor/patches with the approved engine-update
   commit; advance that baseline for an authorized update, retaining the check.

## Integration contracts to recheck

| Area | Contract | Evidence / affected checks |
| --- | --- | --- |
| Tables | Existing-cell navigation uses pure caret/selection commands; upstream text.tab mutates when adding a final row. Preserve dirty/redo boundaries. | tables tests and real keyboard Tab/Shift+Tab. |
| Whole-paragraph deletion | Leaf empties the first selected paragraph before removing the range, so the next paragraph keeps its format (#152). Remove this once the engine keeps it in a single deletion. | paragraph_deletion tests; `delete_whole_paragraphs` in src/editing.rs. |
| Styles | Preview on an isolated sample/session, never the live document. CRUD uses public commands. | styles tests and native popover diagnostics. |
| Headers/fields | Edit the story displayed on the requested page; preserve page hints, body return selection, linked-part semantics and existing footer content when inserting a number. | [Headers](docs/HEADERS_FOOTERS.md), header_footer/page_options/odt_geometry tests. |
| Formatting/page setup | Preserve selection/pending format and use atomic undo/rollback for multi-section operations. | document_tools/page_options/advanced_formatting tests. |
| Search/clipboard | Identity/revision checks before applying stale async results; native clipboard provider ownership controls rich fragments. | recovery_search tests, real contextual row activation. |
| HiDPI | Logical geometry remains separate from raster density; keep the allocation cap and premultiplied buffers. | hidpi tests, native scale 1/2 and installed check. |
| Screen appearance | Screen-only RenderOptions.dark; file export/printing keep document colors. | [Dark-mode report](docs/LOCALIZATION_DARK_MODE.md). |
| Accessible text | Derived active-story index; Unicode offsets map to engine bytes. Old-delete/new-insert notifications must not hold RefCell borrows. | accessible_text tests and [AT-SPI/Orca](docs/ACCESSIBLE_DOCUMENT_TEXT.md). |
| Printing/PDF | Export an isolated document copy; retain temporary resources/application hold until native callbacks finish. | printing tests and portal success/cancel/error harness. |
| Lifetimes | Workspace owners, weak callbacks/back references, removable/cancellable workers and explicit tab teardown. | [GTK audit](docs/GTK_LIFECYCLE_AUDIT_2026-10-31.md). |

## Frontend details that are not engine work

The context menu's deferred unparenting preserves native action dispatch.
Popover pinning never changes modality on a mapped surface; contained contextual
pages restore borrowed controls before the host is detached. Preserve explicit
focus return and scroll position. AdwSplitButton internals and the GtkPopoverMenu
stack hierarchy are small GTK/libadwaita integration boundaries to recheck when
upgrading those libraries.

The [host performance report](docs/HOST_PERFORMANCE_AUDIT.md) explains bounded
thumbnail rasters, pre-allocation fallback, previous/new overlay invalidation and
inactive search. Keep those policies in Leaf. Measure matched inputs/conditions;
API-boundary spans include adapter overhead and are not exclusive engine CPU time.

The release profile uses speed optimization, ThinLTO, one codegen unit and symbol
stripping. Preserve panic unwinding because upstream uses catch_unwind. Ship
optimized release binaries. Current package identity/runtime/permissions and
validation are in [PROJECT_STATUS](PROJECT_STATUS.md), not hardcoded historical
run IDs in this guide.

[Earlier detailed integration notes](docs/history/UPDATING_WORDCRAFT_BEFORE_REORGANIZATION.md)
remain archived with their revisions. They can explain a past decision, but
current locations and policies are those linked above.
