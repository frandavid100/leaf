# Equations

Issue #378, for version 0.2. An equation is written in the window of **Equation (Alt+=)**, which shows what it looks like while it is written. The text can be UnicodeMath, Word's own way of writing equations on one line, or LaTeX.

## How it works

| Part | File |
| --- | --- |
| Text to equation and back, in both notations | [equation_text.rs](../src/equation_text.rs) |
| Finding, changing and drawing an equation of the document | [equations.rs](../src/equations.rs) |
| Structures and signs on offer, in both notations | [equation_palette.rs](../src/equation_palette.rs) |
| The window and its menus | [equations.rs](../src/gnome/equations.rs), [equation_palette.rs](../src/gnome/equation_palette.rs) |

- LaTeX is read by `craft-math`, from the same craft-libs revision as the engine but newer than the engine's own copy: it says which command it doesn't know. Leaf prepares the text first (`$`, `\[ \]`, labels, comments, `\sin(x)`…) because people paste it from articles.
- A backslash with a name that only LaTeX has changes the notation by itself. `\alpha` and a space is α in UnicodeMath too, as in Word.
- `⬚` is a slot to fill in. Tab and Shift+Tab go from one to another. An equation with empty slots can't be inserted.
- Nothing of this is made or read until the window opens. Each menu is drawn the first time it is used, and the preview draws only the room that the equation takes.

## Equations of a file

- The equation stays exactly as the file has it until someone changes it.
- It can be changed if one of the two notations says all of it: Leaf writes the text, reads it again and compares. If only one can, the other is greyed out. If neither can, the window shows the equation and says that it can only be kept.
- What the person doesn't touch keeps what the text can't say, such as the size and the color of the letters (`weave`).
- Tracked changes inside the equation, highlighting and some spacing of matrices would be lost, so those equations can only be kept (`keeps_all`).

## Tested with real documents

Only 8 of the 5,000 DOCX of [the audit](REAL_DOCUMENTS.md) have equations, 35 in all. Before, none could be changed. Now all can, in LaTeX (9 also in UnicodeMath): each one was changed, saved, opened again and compared. 35 are few, so new failures are likely in files with other structures.

```sh
cargo run --release --locked --example equation_audit -- FILE.docx…
```

## Limits

- `\cancel` and chemistry (`\ce`) can't be written. Leaf names the command that it doesn't know.
- `\textcolor` is read and kept, but the text of an equation that is opened again doesn't say its colors.
- Brackets, roots and sums only grow if the computer has a font for mathematics. Windows (Cambria Math), macOS (STIX Two Math) and the Flatpak's runtime (DejaVu Math TeX Gyre) have one; the Ubuntu package recommends it.

Tests: `tests/equations.rs`, `tools/equations378-key-test.sh`.
