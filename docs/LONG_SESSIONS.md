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

`run` takes one document of every ten, with a fixed list of dice for each `--seed`: the same seed
repeats the same session, and another one makes new ones. A round is 20 edits out of about 40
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

RESULTS

## Known and left as it is

- The size, font or highlight given to an equation is not saved, only its colour.
- One mark of a pair that was cut in two (the start of a field or a content control without its
  end) is not saved. The text is.
- The percentage of a few cells' widths becomes a width in points, the same one.
