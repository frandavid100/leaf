# Leaf website

Leaf's page is now part of the website of [Posy](https://frandavid100.github.io/posy/leaf.html),
with its sister apps. David decided it on 30 December 2026. This folder keeps what has to stay
at the old address:

- `index.html` (English) and `es.html` (Spanish) only lead to the new page. Links to a section
  of the old one (`#features`, `#project`, `#install`) lead to the same section there.
- `word.html` and `word-es.html` give the results of opening 10,000 Word documents. The new page
  links to them. Their figures come from `docs/REAL_DOCUMENTS.md`, and must be measured again
  with the version they are published with, as must the line in the Word section of the new page.
  A change goes in both languages. They must not promise full Word compatibility nor anything
  that is only in a candidate.

`images/en/` and `images/es/` keep the four windows the old page showed, and `share.png`, the
picture for links shared elsewhere. They are the same captures as in `docs/screenshots/`.

To try it, run `python3 -m http.server` in this folder and open the address it prints.

**Publishing:** `.github/workflows/website.yml` publishes this folder on GitHub Pages when
it changes in `main`. Pages must be enabled once in the repository settings, with GitHub
Actions as the source.

The Inter typeface is included under the [SIL Open Font License](fonts/LICENSE-Inter.txt).
