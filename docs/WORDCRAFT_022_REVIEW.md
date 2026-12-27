# WordCraft 0.22 update

David chose this update on 27/12/2026 ([#292](https://github.com/frandavid100/leaf/issues/292)).
It ships in the second alpha.46 candidate ([scope](ALPHA46_REVIEW.md)), not published yet.

## Pinned base

- WordCraft 0.22.0, `e059dd7ec2d5477a367195d7789ad085a39a8368` (Leaf used 0.17.0).
- craft-libs `c09cc994ba803972cbf7ae7f0c911035a6f43ce4`, the revision that release uses.
- Language data `02f5956811881daad9ea25c87501671b1e140a97`.
- Rust minimum still 1.95. New crates are locked to the versions in WordCraft's own lock file.

## ODT preservation

Upstream moved the ODT code out of wordcraft-formats, so Leaf's delta is ported to
snapshots of craft-odf and craft-flow. What it preserves does not change.
[Delta and reproduction](../patches/README.md).

The first candidates with 0.22 lost part of an ODT's formatting on every save, even without
edits: borders set in a style, the font of the bullets, the footer's spacing and the styles
not in use. Alpha.45 kept them. WordCraft 0.22 drops what it had kept from the file while it
converts the document between its two models. Leaf now carries it across, and
`tests/odt_kept_markup.rs` saves an ODT with all of that and checks that it is still there.
With the test document of the candidate, `content.xml` is again identical to alpha.45's and
`styles.xml` keeps every style. As in alpha.45, changing a style in Leaf rewrites that style
from what WordCraft models, and it loses a border it had.

## Changes in Leaf

| Engine change | What Leaf does |
| --- | --- |
| Find and Replace refuse unknown parameters | The unused `highlight` parameter is no longer sent. Without this, every search failed. |
| Replace curls typed quotes | Turned off for Leaf's Replace: quotes stay as typed, and text captured by a regular expression is not altered. |
| Copy is unavailable without a selection | Reading the selected text at a caret gives an empty text again. Without this, Insert Link did not open at a caret. |
| Format Painter carries paragraph formatting only from a caret, a whole paragraph or several paragraphs | Adopted, as in Word. Copying from part of a paragraph now paints character formatting only. |
| Option button groups in ODT forms cannot be saved as DOCX | Leaf explains it in the user's language, also before autosave tries. |
| More embedded fonts and codecs | Packages now include the notices of WordCraft, craft-libs and the embedded fonts ([vendor/licenses](../vendor/licenses)). |

## What users will notice

- New documents use Inter, which is embedded. Documents that name Aptos, when it is not
  installed, are drawn in Inter instead of Carlito. It is wider, so they can take more pages.
- Words pasted right after `.`, `!` or `?` get a space before them.
- Better ODT and DOCX fidelity, table pagination and saving to network folders, from upstream.
- The optimized Linux executable grows from 48.0 to 68.7 MB.

## Validation

- `cargo test --locked`: the 248 existing tests pass, plus five
  new ones in `tests/wordcraft022.rs`.
- The craft-odf and craft-flow tests from upstream pass with the delta applied, with one
  expectation changed on purpose (see the patch notes).
- 26 interface checks pass in English and Spanish under Xvfb with the optimized build, and
  the pointer checks that run in that environment.
- 16 DOCX/ODT files compared between 0.17 and 0.22: same page count in all except the two
  that name Aptos (7 to 8 and 8 to 9 pages). Body text survives a DOCX and an ODT roundtrip in all.

## Limits

- #152 and #99 still reproduce with their audits. Upstream has no change for #1 or #277.
  #281 improves only in part: the line between shaded paragraphs, not the inner spacing.
- An ODT that has option buttons and also something that Leaf only keeps in DOCX, such as
  continuous sections, cannot be saved in either format. Leaf says so and writes nothing.
- The comparison uses small and synthetic files. Real documents, GNOME OS, physical printing
  and network folders are still to be tested by a person.
