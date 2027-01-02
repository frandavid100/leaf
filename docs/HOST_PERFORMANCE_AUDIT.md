# Leaf host diagnosis and optimization

Request: measure performance and fix only the Leaf layer. Any possible
WordCraft change must be proposed upstream, without modifying it here.

## Method

The alpha.12 host is first instrumented without changing its behavior, and that
optimized executable is kept as the reference. It is compared with the candidate
on the same Ubuntu 24.04 runner, GTK/Xvfb and GSK Cairo, using AB/BA ordering
and two fresh processes per version and size. Each process uses a temporary
profile and only synthetic documents of 120, 600 or 1800 paragraphs with
accented text.

Fixture generation/saving is excluded from import timings. DOCX and ODT are
imported from freshly created files (warm disk cache), the first layout is
measured, and then the initial widgets/rasters. Cursor movements, scrolling,
typing/undo and active/closed search are checked. The canonical document must
end up identical to the initial one.

The `leaf.*` spans are inclusive. The `boundary.*` spans delimit calls to the
engine's public APIs through the adapters: they include their small Leaf cost,
and are not an exclusive CPU profile of WordCraft. The counters add a small
instrumentation cost to both versions; the timings describe this diagnosis, not
a normal session. Do not add up nested spans or attribute all the time of an
operation to a single component.

Besides time, repaint requests, GTK bounds queries and created search rows are
counted. These counters distinguish eliminated work from CI fluctuations. RSS
is recorded per phase: it includes this test's documents and verification
copies, and is not equivalent to the consumption of a normal session nor a
promise of lower memory. Rasters already had a cache limited to the visible
area; that policy is kept.

## Leaf-only changes

- The selection layer repaints the union of the previous and current pages;
  this removes the marks left when deselecting, closing search or changing
  page. During the cursor animation only its page is invalidated. Entering or
  leaving headers/footers keeps full invalidation of their guides.
- Thumbnails query the current bounds of the GTK widgets by binary search. No
  CSS heights that could become stale when the window changes are stored.
  Before allocation, the same approximate bounds as the previous version are
  used, precomputed when building the list. Still-matching bounds of newly
  added widgets are treated as unallocated; not all visible thumbnails are. A
  weak, coalesced callback updates the bounds after the panel's fit/size
  changes. Only the visible thumbnails and the small cache are traversed to
  evict the previous ones.
- Closed search keeps the query, but stops running the searcher and rebuilding
  its rows on edit. When reopened, it is recomputed against the current
  revision. Thumbnails hidden by search/headings are not rasterized.

`Cargo.toml`, `Cargo.lock`, `vendor/`, `patches/`, the WordCraft revision and
the renderer do not change. The workflow checks that boundary via `git diff`.

## Correctness

The non-GUI tests compare the binary search with a full traversal on lists
with variable heights, gaps and exact edges, plus a list of 10,000 entries with
a bounded number of queries. The GTK test compares the cache with all real
bounds at the start, middle and end of the panel; it checks repainting of the
previous selection, closing and reopening search after editing, and exact
restoration of the document through undo. Existing regressions for headers,
zoom/HiDPI, animation, search and lifecycle are kept.

## Results

The AB/BA comparison passes at all three sizes. Each version runs twice per
size on the same runner. Medians of the widget and initial raster construction
phase, **not including import or first layout**:

| Pages | Thumbnails initially rasterized | Initial phase, ms (before → after) |
| --- | --- | --- |
| 11 | 11 → 4 | 29.02 → 16.68 |
| 55 | 55 → 4 | 111.95 → 20.92 |
| 164 | 164 → 4 | 315.90 → 30.83 |

At 164 pages, 80 cursor movements: **13,120 → 80** operations (`overlay_queue`), 1.259 → 0.991 ms in this sample.

At 164 pages, 80 cached thumbnail updates: **13,120 → 1,440** operations (`thumbnail_bounds`), 2.581 → 0.324 ms in this sample.

At 164 pages, 4 requested updates with search closed: **288 → 0** operations (`search_rows`), 103.335 → 0.002 ms in this sample.

The first layout and the eight inserts/undos show no consistent improvement
that should be attributed to these changes. WordCraft is not modified or
internally sped up. The lower RSS observed on the large documents is
consistent with avoiding unnecessary initial rasters, but two samples do not
justify a general memory promise. The work counters are the most direct
evidence; do not multiply their ratios by the speed of the whole app.

No specific engine defect has been isolated that would justify an upstream
issue. The import/layout/rasterization phases are recorded for a future
reproduction if a problematic case appears; any change there will be proposed
to WordCraft, keeping this branch free of engine modifications.

[Durable evidence, revisions and per-phase results](HOST_PERFORMANCE_VALIDATION.json).


## Reproduce

```sh
cargo test --locked
cargo build --release --locked --features gui --bin wordcraft-gnome
XDG_CONFIG_HOME=$(mktemp -d) XDG_STATE_HOME=$(mktemp -d) \
  GSK_RENDERER=cairo xvfb-run -a \
  ./target/release/wordcraft-gnome --host-cache-ui-test
python tools/performance_compare.py /ruta/referencia /ruta/candidato
```

The `--performance-ui-test` flag enables metrics exclusively for that synthetic
diagnosis. No documents or metrics are recorded in normal use. It is not a new
per-version compatibility suite, nor does it repeat the 24-file corpus. Nor
does it replace the human Wayland/GNOME OS or GPU test.

GTK documentation consulted:

- https://docs.gtk.org/gtk4/drawing-model.html
- https://docs.gtk.org/gtk4/method.Widget.queue_draw.html
- https://docs.gtk.org/gtk4/method.Widget.compute_bounds.html

## Delivery

[Alpha.13](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-alpha.13)
published after passing the cache regression on the installed Flatpak, the
update from alpha.12 and the real AT-SPI/Orca test. 99 tests and full GTK
regressions. Artifacts downloaded/verified and eight assets cross-checked;
revisions, hashes and installed results are in the linked JSON.
The public screenshots have not been replaced and Weblate remains the user's
responsibility.

## Typing in long documents (30 December 2026)

Measured with a synthetic 142-page document with 20 pictures and a 2-page one, in Xvfb without a
graphics card: a key is sent with XTest and the page is read until the letters after the caret
move. Median of 14 keys, the same computer for every build.

| Build | 142 pages, Cairo | 142 pages, OpenGL in software | 2 pages, Cairo |
| --- | --- | --- | --- |
| beta.1 | 134 ms | 126 ms | 31–39 ms |
| changes in Leaf | 44 ms | 55 ms | 18 ms |
| and in the engine | 35 ms | 55 ms | 19 ms |

What took the time, found with `perf`:

- Each key looked for the captions of pictures and tables through all the text several times.
  Now a quick look at the paragraphs' objects says that there are none.
- The spelling panel checked again every paragraph with a finding. A paragraph that did not
  change, under the same styles, preferences and dictionaries, keeps its findings.
- The caret was drawn inside its page, so each frame of its fade or its glide painted the whole
  page. The canvas draws it now. A blinking caret went from 37 % of a core to 3 % with OpenGL
  in software.
- Page pictures were in an order of colors that Cairo converts again on each frame.
- Tooltips, the Undo and Redo lists and the rows of the format bar are only written when they
  change. The lists are written again when they open.

The engine's layout took 13 ms per key in this document and takes 6. For each paragraph it worked
out the border group with its neighbours three times and looked for objects in every character.
The pages of the 10,000 documents of [REAL_DOCUMENTS](REAL_DOCUMENTS.md), before and after typing,
are the same with both versions.

Without a graphics card, OpenGL needs about 20 ms more than Cairo to draw a page.

### Second round: only what changes

Same document and computer, median of 30 keys. LibreOffice Writer 24.2 takes 3 to 5 ms there.

| Build | 142 pages, Cairo | 142 pages, OpenGL in software |
| --- | --- | --- |
| after the first round | 27 ms | 41 ms |
| now | 15 ms | 18 ms |

| Resident memory, Cairo | open | after typing | after paging through |
| --- | --- | --- | --- |
| after the first round | 295 MB | 323 MB | 352 MB |
| now | 264 MB | 281 MB | 321 MB |
| Writer, GTK 3 interface | 304 MB | 308 MB | 332 MB |

- An edit draws again only the rows of the page that differ, in the engine (`PageDraws`,
  `render_rows`) and on screen: `PagePaintable` keeps the page in tiles and puts those rows over
  them. Heights that are a power of two are avoided: Mesa compiles another shader for them, 0.2 s
  in the middle of a word.
- The text for screen readers is read after the frame that shows the letter.
- The layer over each page is only drawn when it has something: a selection, a table's handles, a
  search. The caret alone doesn't repaint it.
- On a dense screen, a page whose raster lacked a pixel of its place was stretched to fit, which
  blurred its text a little. The last row and column are repeated instead.
- Laid-out paragraphs and pictures keep no spare room, and free memory goes back to the system
  after 4 seconds of rest.

`cargo run --release --example page_updates 0 1 FILES` types in real documents and compares what
is drawn over the page with the whole page. In the 10,000 documents of
[REAL_DOCUMENTS](REAL_DOCUMENTS.md), 327,627 updates: 27, in 9 documents, differ by more than one
level of color, by 2 levels or in at most 6 values of the page.

### Third round: what a letter doesn't touch

Final build with LTO. A letter every half second, from the ninth on (30 or 24 letters); a burst is
40 letters at once. LibreOffice Writer 24.2 has its GTK 3 interface.

| No graphics card | Leaf, 142 pages | Writer, 142 pages | Leaf, 2 pages | Writer, 2 pages |
| --- | --- | --- | --- | --- |
| Until a letter is seen, median | 5.3 ms | 4.2 ms | 5.9 ms | 4.8 ms |
| The same, slowest tenth from | 7.1 ms | 4.9 ms | 6.8 ms | 5.4 ms |
| Burst, each letter | 2.2 ms | 0.7 ms | 3.0 ms | 0.5 ms |

The round before took 16 ms at 142 pages. A GTK window that only paints a dot again takes 1 ms.

| Memory (Pss), 142 pages | open | after typing | after paging through |
| --- | --- | --- | --- |
| Leaf | 133 MB | 129 MB | 150 MB |
| Writer | 277 MB | 281 MB | 306 MB |

- The engine lays out again from a checkpoint before the edit and stops where a page begins as it
  did. A laid-out letter takes 34 bytes instead of 84.
- Only the changed end of a line is drawn; its pixels go over those of the key before.
- GTK gave Cairo the shadows and borders of all pages and thumbnails for each frame, seen or not:
  1.5 ms of 142 pages. `visible_children` leaves out those outside the viewport: 0.35 ms.
- Any change of a label or a menu measures the whole window again, and with the pointer over the
  page GTK then shows the scroll bar and fades it for a second, during which a key waits up to
  16 ms for its frame. The closed Review panel's status and the Undo lists now wait.
- The format bar, the spelling check and the menus are refreshed after the frame of the letter,
  and a letter no longer waits for the frames of the caret's glide.
- Without a graphics card GTK draws with Cairo and OpenGL is never loaded (`graphics`): 60 to
  140 MB less. All threads share one heap, and free memory goes back after typing and paging.

What is left for each letter is spread over laying out its paragraph, drawing the rest of its
line and GTK's own frame; none of them alone would make up the difference with Writer.

The 10,000 documents of [REAL_DOCUMENTS](REAL_DOCUMENTS.md) have the same pages with both engines.

### Fourth round: memory that stayed

1 January 2027, after beta.2, same machine without a graphics card. Memory of the process's own
data (`Pss_Anon`), before and after:

| Document | at most while typing | at rest after typing | processor per letter |
| --- | --- | --- | --- |
| Table, 87 pages | 258 → 166 MB | 205 → 137 MB | 128 → 33 ms |
| Thesis, with notes and contents | 154 → 147 MB | 115 → 106 MB | 60 → 27 ms |
| Novel | 145 → 114 MB | 101 → 97 MB | 20 → 14 ms |
| Word manual | 91 → 74 MB | 73 → 64 MB | 17 → 11 ms |
| Home, four documents to recover | 141 → 73 MB | 54 → 35 MB | |

- Each letter in a table laid out all its rows. The engine now keeps the place of the rows that
  start pages and the size of the others (`kept_rows`), and undo steps share unchanged cells.
- Footnotes that start again on each page made every letter lay out the document twice.
- A recovery copy was read back whole to check it. Now it is compared a block, or a row, at a time.
- Refreshing the contents and references in each pause laid out a copy of the document. It now
  uses the page numbers already shown (`Session::share_pages`).
- Listing the documents to recover, and drawing each one, read it three times. The list keeps none,
  and the preview lays out the beginning only (`keep_beginning`), unless the first page shows page
  totals or headings from further on.
- Free memory also goes back after writing a recovery copy and after drawing those previews.

The first pause after opening a document with contents written by another program still rebuilds
them once, which is the thesis's peak.

Two things needed no change. Without a graphics card nothing is painted while nothing changes. And
the shadows of the header and the toolbars stay after partial redraws with Cairo, in GTK 4.14.5
and 4.24.1 on X11; Wayland was not tried.

The 10,000 documents have the same pages with both engines, but for one that shows the time. Typing
in 625 of them gives the pages of laying them out anew.

### Fifth round: pictures and the first pause

1 January 2027, after beta.4, same machine without a graphics card. `Pss_Anon`, before and after:

| Document | after paging through | the same, at rest | at most while typing | at rest after typing |
| --- | --- | --- | --- | --- |
| Brochure, 13 MB of pictures | 121 → 85 MB | 80 → 45 MB | 105 → 57 MB | 83 → 48 MB |
| 30 photos of 12 megapixels, 62 MB | 120 → 112 MB | 109 → 102 MB | 172 → 113 MB | 111 → 105 MB |
| Thesis with contents from LibreOffice | 81 → 75 MB | 81 → 75 MB | 127 → 101 MB | 94 → 87 MB |

- Decoded pictures stayed until they filled 128 MB. Four seconds after the last change, only those
  of the pages in view stay (`PageDraws::keep_only_pictures_of`). Going back to another page decodes
  its pictures again, as the first time.
- Freeing the first large picture raised the size from which glibc gives blocks back at once, and the
  next ones left gaps. The size is now fixed at 2 MB (`memory::keep_little`). With 256 KB, as in
  Petal, each letter took 0.3 ms more, because the line drawn for it went back to the system too.
- The check of a recovery copy held all its pictures again. It now reads them one by one.
- Rebuilding contents written by another program laid out every paragraph on a copy of the document.
  The copy now starts with the paragraphs already laid out (`LayoutCache::shared`).

A letter in 142 pages takes the same 5 ms, and opening takes the same time. In 2,233 real DOCX with
fields, refreshing them gives the same document with and without shared paragraphs, and the pages of
laying it out anew.

What is left with many photos is the pictures as they are in the file, which Leaf keeps in memory
once.

### Sixth round: opening and the program itself

2 January 2027, after beta.4, same machine without a graphics card. Five rounds in the same run, whole
memory of the process (Pss), beta.4 and now:

| | beta.4 | now |
| --- | --- | --- |
| Blank document | 88.7 MiB | 71.4 MiB |
| Letter | 96.7 MiB | 77.8 MiB |
| Novel, DOCX | 156.7 MiB | 140.6 MiB |
| Thesis, DOCX | 143.9 MiB | 128.3 MiB |
| Long table | 215.5 MiB | 192.6 MiB |
| Mean of 13 documents | 136.5 MiB | 119.2 MiB |
| Open a large file | 1.10 s | 0.96 s |
| Open the application | 0.33 s | 0.32 s |
| A letter | 6.7 ms | 6.5 ms |

The last two are within the variation of the measure. The mean includes the fifth round, seen above all
in documents with pictures.

- Laying out a document checked the spelling of all of it before showing the first page. Each paragraph
  is now checked the first time it is drawn.
- The file waited for the window. It is now read and laid out in another thread while the window is
  built (`read_ahead`), and so is the dictionary (`read_dictionary`).
- The review of the document looked for the corrections of a word each time it appeared. It now keeps
  them by word and language (`Corrections`).
- Plain text went through the rules for joined letters and East Asian lines.
- The program holds 52 MB of code and runs 3 of them to open, spread over all of it, and the system
  brings code in blocks of 64 KB. `tools/link_in_order.py` places the functions that run first
  together, as listed in `packaging/startup-functions.txt`. This alone is about 25 MB less.

The list loses names as the code changes. A build says how many it found; `tools/record-startup.sh`
writes it again in about two minutes, and it is best done for each version. Without LLD the program is
linked as before. Windows and macOS are linked as before too.

Rejected: whole-program optimization (fat LTO) makes the program 9 MB smaller, but not faster nor lighter
in memory, and its link takes 8 minutes instead of 3.

The pages of 2,516 documents, with their spelling marks, are the same with both engines.
