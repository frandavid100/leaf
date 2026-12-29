# Leaf website

Static pages, with no build step: `index.html` (English) and `es.html` (Spanish) share
`style.css`. A change of text goes in both. `word.html` and `word-es.html` give the results of
opening 10,000 Word documents: their figures come from `docs/REAL_DOCUMENTS.md`, and must be
measured again with the version they are published with, as must the line in the Word section.

To try it, run `python3 -m http.server` in this folder and open the address it prints.

**Screenshots:** the files in `images/` are links to the approved captures in
`docs/screenshots/`. To replace one, point its link to the new file:
`ln -sf ../../docs/screenshots/NEW.png images/main.png`. If its size is not 1074 × 890, update
`width` and `height` in both pages.
If the document or its photographs change, update the credits in the footer.

**Text:** short sentences that appeal to how writing with Leaf feels, not to reasons.
They say the four things that decide whether someone tries it: clean, simple, compatible
with Word, and free of accounts, ads and subscriptions. Leaf is for
everyone: Linux, GNOME and Windows are named only where people choose a download.
The order is deliberate: clean, simple, nothing missing, works with Word, yours, everyone’s,
still young, download. The five advantages share one shape (title, text and picture), and the
three closing sections another (title, text and buttons). Keep new sections in one of the two.
`images/pages.svg` and `images/yours.svg` are our own drawings, in the style of the app icon.
Explanations, feature lists, shortcuts and step-by-step detail belong in the documentation. They
describe the published version, and must not promise full Word compatibility nor anything
that is only in a candidate.

**Publishing:** `.github/workflows/website.yml` publishes this folder on GitHub Pages when
it changes in `main`. Pages must be enabled once in the repository settings, with GitHub
Actions as the source.

The Inter typeface is included under the [SIL Open Font License](fonts/LICENSE-Inter.txt).
