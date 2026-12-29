# Long editing sessions

A manual audit: the program edits real documents for a long time, at random, and checks that nothing
is lost. It is not a release requirement. First run: 29/12/2026, on the way to the beta.

## How to repeat it

The documents are those of [real documents](REAL_DOCUMENTS.md).

```sh
cargo build --release --locked --example long_sessions
python3 tools/long_sessions.py run ~/napierone/docx ~/sessions --every 10 --rounds 4 --seed 2
python3 tools/long_sessions.py kill ~/napierone/docx ~/kills --every 100
```

`run` takes one document of every ten, and the same `--seed`
always repeats the same sessions; another one makes new ones. A round is 20 edits out of about 40
kinds (typing, keys, formatting, styles, tables, pictures, shapes, notes, comments, tracked
changes, links, equations, indexes, headers, Replace All, Undo, copy and paste). Then it:

1. undoes the round one step at a time, comparing the document with what it was at each step, and
   redoes it;
2. compares the layout kept while editing with one made from nothing, and draws a page;
3. saves, opens the file again, and compares it with the document that was saved;
4. goes on, half of the times with the document it opened.

`LEAF_TRACE=1 target/release/examples/long_sessions FILE FOLDER SEED ROUNDS EDITS docx PICTURE` tells
every edit of one session, and what saving changed.

`kill` edits with the recovery copy on, stops the program without warning after 11 to 24 seconds,
and opens the copy. It must be exactly one of the states the document went through. It also saves
a file now and then, which must open even if the program was stopped while writing it.

## What it found

No crash and no damaged file. Undo and Redo always gave back the same document, the layout was
always the same as one made from nothing, and saving as ODT (420 documents, 28,000 edits) changed
nothing. Of 50 documents stopped without warning, every edited one was recovered exactly, and the
work lost was 2 seconds in the middle and 9.5 at most.

Memory rises during the first edits, because of Undo, and then stays: after 1,000 edits the eight
documents tried used 90 to 300 MB, the same as after 150 to 300.

Fixed, with tests in `tests/long_sessions.rs`:

- Replace All and Clean Up Text with more than 500 changes could not be undone whole, and took
  the earlier Undo steps with them: Undo holds 500 steps, and each change was one until the end.
- Replace All searched the whole document again for each match: 40 seconds with a common letter
  in a long document, now about one.
- A paragraph of up to 16 letters with a drop cap was joined to the next one on opening the file.

## Known and left as it is

- The size, font or highlight given to an equation is not saved, only its colour.
- The links inside a table of contents lose the look of links on opening, as in Word.
- The field of a table of contents may open one paragraph later, where its first entry is.
- One mark of a pair that was cut in two (the start of a field or a content control without its
  end) is not saved. The text is.
- The percentage of a few cells' widths becomes a width in points, the same one.
