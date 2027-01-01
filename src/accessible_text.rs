//! Read-only character/position index for assistive technology. WordCraft owns
//! all editing, selection, undo and pagination; there is no second text buffer.
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};
use unicode_segmentation::UnicodeSegmentation;
use wordcraft_doc::{
    Align, CharProps, Document, ParaProps, Paragraph as DocParagraph, Path, Pos, StoryRef,
    numbering::{Counters, NumberingIndex},
    para::{InlineObject, OBJ},
    props::{NumRef, Underline},
    resolve::ResolvedChar,
    section::NumFormat,
};
use wordcraft_engine::Session;

#[derive(Clone, Debug)]
struct Paragraph {
    path: Path,
    /// The paragraph's text, unless it is read as it is.
    text: Option<Arc<str>>,
    /// Where its text starts in the text that is read, in bytes, after the list's label.
    byte: usize,
    /// Where it starts in the text that is read and how long it is, in characters.
    start: u32,
    len: u32,
    /// The characters of its number or bullet and the space after, which the document doesn't
    /// have as text.
    label: u32,
    // Objects read as words: their character in the paragraph and how many are read instead,
    // none for the ends of a bookmark or a comment.
    images: Vec<(u32, u32)>,
}
impl Paragraph {
    /// Where the paragraph's character `n` starts in the text that is read.
    fn read_offset(&self, n: u32) -> u32 {
        let (marks, read) = self
            .images
            .iter()
            .take_while(|(at, _)| *at < n)
            .fold((0, 0), |(marks, read), (_, len)| (marks + 1, read + len));
        self.label + n + read - marks
    }
    /// The paragraph's character at `read`, and the range of what is read as one piece: an
    /// image, or the label of the list, which is at the start of the text.
    fn character(&self, read: u32) -> (u32, Option<(u32, u32)>) {
        let Some(read) = read.checked_sub(self.label) else {
            return (0, Some((0, self.label)));
        };
        // What was read for the objects before, and how many they were.
        let (mut words, mut marks) = (0, 0);
        for (at, len) in &self.images {
            let start = at + words - marks;
            if read < start {
                break;
            }
            if read < start + len {
                let start = self.label + start;
                return (*at, Some((start, start + len)));
            }
            words += len;
            marks += 1;
        }
        (read + marks - words, None)
    }
}

/// The words of a text, in one line.
fn one_line(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// What is read in the place of an object: what it shows, a description, or nothing for the
/// marks that aren't seen. Anything else, as a decorative image, keeps its object mark.
fn object_text(object: &InlineObject) -> Option<String> {
    match object {
        InlineObject::Image { .. } if !object.is_decorative() => {}
        InlineObject::BookmarkStart { .. }
        | InlineObject::BookmarkEnd { .. }
        | InlineObject::CommentStart { .. }
        | InlineObject::CommentEnd { .. }
        | InlineObject::PermStart { .. }
        | InlineObject::PermEnd { .. }
        | InlineObject::ControlStart { .. }
        | InlineObject::ControlEnd
        | InlineObject::FieldStart { .. }
        | InlineObject::FieldEnd => return Some(String::new()),
        InlineObject::PositionalTab { .. } => return Some("\t".into()),
        InlineObject::Field { .. }
        | InlineObject::Equation { .. }
        | InlineObject::Ruby { .. }
        | InlineObject::Opaque { .. } => {
            return Some(one_line(object.plain_text())).filter(|text| !text.is_empty());
        }
        _ => return None,
    }
    let description = one_line(object.alt_text());
    Some(if description.is_empty() {
        format!("[{}]", crate::t!("Image without a description"))
    } else {
        format!("[{}: {description}]", crate::t!("Image"))
    })
}

/// The numbers and bullets of the lists, as the pages show them.
struct Labels<'a> {
    doc: &'a Document,
    lists: NumberingIndex<'a>,
    counters: Counters,
    /// The list that each style gives: finding it is slow, and there are few.
    styles: HashMap<Option<&'a str>, Option<NumRef>>,
}
impl<'a> Labels<'a> {
    fn new(doc: &'a Document) -> Self {
        Self {
            doc,
            lists: NumberingIndex::new(&doc.numbering),
            counters: Counters::default(),
            styles: HashMap::new(),
        }
    }
    /// The label of `p`. It counts, so it has to be asked once for each paragraph, in order.
    fn next(&mut self, p: &'a DocParagraph) -> Option<String> {
        let list = p.props.numbering.or_else(|| {
            *self
                .styles
                .entry(p.props.style.as_deref())
                .or_insert_with(|| self.doc.styles.resolve_para(&p.props).numbering)
        });
        let label = list.filter(|n| n.num != 0).and_then(|n| {
            let bullet = self.lists.level(n.num, n.level)?.format == NumFormat::Bullet;
            // An empty paragraph that only ends a section has no number.
            if p.only_ends_section() && !bullet {
                return None;
            }
            let (label, _) = self
                .counters
                .next_label_indexed(&self.lists, n.num, n.level)?;
            // The character of a bullet often means something only in its own font.
            let label = if bullet {
                "•".into()
            } else {
                one_line(&label)
            };
            (!label.is_empty()).then_some(label)
        });
        if p.section.is_some() {
            self.counters.section_break(&self.doc.numbering);
        }
        label
    }
}

/// Formatting as assistive technology reads it: names and values.
pub type Attributes = Vec<(&'static str, String)>;

fn character_attributes(c: &ResolvedChar) -> Attributes {
    let or = |on: bool, yes: &str, no: &str| (if on { yes } else { no }).to_owned();
    vec![
        ("family-name", c.font.clone()),
        ("size", format!("{}pt", c.size)),
        ("weight", or(c.bold, "700", "400")),
        ("style", or(c.italic, "italic", "normal")),
        (
            "underline",
            match c.underline {
                Underline::None => "none",
                Underline::Double => "double",
                _ => "single",
            }
            .to_owned(),
        ),
        (
            "strikethrough",
            or(c.strike || c.double_strike, "true", "false"),
        ),
    ]
}

fn paragraph_attributes(doc: &Document, props: &ParaProps) -> Attributes {
    let id = props.style.as_deref().unwrap_or("Normal");
    let name = doc.styles.get(id).map_or(id, |s| s.name.as_str());
    let align = match doc.styles.resolve_para(props).align {
        Align::Left => "left",
        Align::Center => "center",
        Align::Right => "right",
        Align::Justify | Align::Distribute => "fill",
    };
    vec![
        ("paragraph-style", name.to_owned()),
        ("justification", align.to_owned()),
    ]
}

/// Where the caret is, for what a screen reader can't know from the text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    paragraph: Option<Path>,
    /// The paragraph's heading level, 0 for the document's title.
    heading: Option<u8>,
    /// The table, its rows and columns, and the caret's row and column, from 1.
    cell: Option<(Path, [usize; 4])>,
    selected_cells: usize,
}
impl Place {
    pub fn of(s: &Session) -> Self {
        let caret = &s.sel.focus;
        let heading = s.doc.para_at(caret).and_then(|p| {
            let level = s.doc.styles.resolve_para(&p.props).outline_level;
            level
                .filter(|level| *level < 9)
                .map(|level| level + 1)
                .or((p.props.style.as_deref() == Some("Title")).then_some(0))
        });
        let cell = caret.path.cell().and_then(|(path, row, cell)| {
            let table = s.doc.table(caret.story, &path)?;
            let columns = |row: &wordcraft_doc::Row| row.cells.iter().map(|c| c.span()).sum();
            let columns = table.rows.iter().map(columns).max().unwrap_or(0);
            let column = table.grid_col(row, cell) + 1;
            Some((path, [table.rows.len(), columns, row + 1, column]))
        });
        Self {
            paragraph: Some(caret.path.clone()),
            heading,
            cell,
            selected_cells: s
                .cell_range()
                .map_or(0, |_| wordcraft_engine::cmd::table::selected_cells(s).len()),
        }
    }
    /// What to say on arriving here from `old`.
    pub fn news(&self, old: &Self) -> Option<String> {
        use crate::{i18n::interpolate, t};
        let mut news = Vec::new();
        match (&self.cell, &old.cell) {
            (Some((table, [rows, columns, row, column])), before) => {
                if before.as_ref().is_none_or(|(path, _)| path != table) {
                    news.push(interpolate(
                        t!("Table, rows: {rows}, columns: {columns}"),
                        &[("rows", rows.to_string()), ("columns", columns.to_string())],
                    ));
                }
                let moved = before
                    .as_ref()
                    .is_none_or(|(path, at)| path != table || at[2..] != [*row, *column]);
                if moved && self.selected_cells < 2 {
                    news.push(interpolate(
                        t!("Row {row}, column {column}"),
                        &[("row", row.to_string()), ("column", column.to_string())],
                    ));
                }
            }
            (None, Some(_)) => news.push(t!("Outside the table").into()),
            (None, None) => {}
        }
        if self.selected_cells > 1 && self.selected_cells != old.selected_cells {
            news.push(interpolate(
                t!("Selected cells: {count}"),
                &[("count", self.selected_cells.to_string())],
            ));
        }
        if let Some(level) = self.heading
            && (self.heading != old.heading || self.paragraph != old.paragraph)
        {
            news.push(match level {
                0 => t!("Title").into(),
                _ => interpolate(t!("Heading level {level}"), &[("level", level.to_string())]),
            });
        }
        (!news.is_empty()).then(|| news.join(". "))
    }
}

/// Characters from one of `TextIndex::marks` to the next.
const MARK: usize = 64;

#[derive(Clone, Debug)]
pub struct TextIndex {
    story: StoryRef,
    text: String,
    /// Where every `MARK`th character starts, to turn AT-SPI's character offsets into bytes and
    /// back without a number kept for each letter of the document.
    marks: Vec<u32>,
    count: u32,
    paragraphs: Vec<Paragraph>,
    paths: BTreeMap<Path, usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub start: u32,
    pub old_end: u32,
    pub new_end: u32,
}

impl Default for TextIndex {
    fn default() -> Self {
        Self {
            story: StoryRef::Body,
            text: String::new(),
            marks: vec![0],
            count: 0,
            paragraphs: Vec::new(),
            paths: BTreeMap::new(),
        }
    }
}

impl TextIndex {
    pub fn new(doc: &Document, story: StoryRef) -> Self {
        let mut out = Self {
            story,
            ..Default::default()
        };
        let mut count = 0;
        let mut labels = Labels::new(doc);
        for path in doc.para_paths(story) {
            let Some(p) = doc.para(story, &path) else {
                continue;
            };
            if !out.paragraphs.is_empty() {
                out.text.push('\n');
                count += 1;
            }
            let start = count;
            if let Some(label) = labels.next(p) {
                out.text.push_str(&label);
                out.text.push(' ');
                count += label.chars().count() as u32 + 1;
            }
            let (label, byte) = (count - start, out.text.len());
            let mut images = Vec::new();
            // Most paragraphs are read as they are. The whole document is read again on
            // every key, so they are taken in one piece.
            let special =
                |c: char| matches!(c, OBJ | '\0' | '\n' | '\u{000b}' | '\u{000c}' | '\u{000e}');
            let plain = !p.text.contains(special);
            if plain {
                out.text.push_str(&p.text);
                count += p.text.chars().count() as u32;
            }
            let walked = if plain { "" } else { p.text.as_str() };
            for (at, (off, ch)) in walked.char_indices().enumerate() {
                if ch == OBJ
                    && let Some(text) = p.object_at(off).and_then(object_text)
                {
                    let len = text.chars().count() as u32;
                    images.push((at as u32, len));
                    out.text.push_str(&text);
                    count += len;
                    continue;
                }
                // Preserve character positions while avoiding C-string truncation
                // and representing manual line/page breaks as readable newlines.
                out.text.push(match ch {
                    '\0' => '\u{fffd}',
                    '\u{000b}' | '\u{000c}' | '\u{000e}' => '\n',
                    _ => ch,
                });
                count += 1;
            }
            out.paths.insert(path.clone(), out.paragraphs.len());
            out.paragraphs.push(Paragraph {
                path,
                text: (!plain).then(|| Arc::from(p.text.as_str())),
                byte,
                start,
                len: count - start,
                label,
                images,
            });
        }
        out.count = count;
        out.marks = out
            .text
            .char_indices()
            .step_by(MARK)
            .map(|(i, _)| i as u32)
            .collect();
        if out.marks.is_empty() {
            out.marks.push(0);
        }
        out
    }
    /// Where the character at `offset` starts; for the text's length, its end.
    fn byte(&self, offset: u32) -> Option<usize> {
        if offset >= self.count {
            return (offset == self.count).then_some(self.text.len());
        }
        let from = *self.marks.get(offset as usize / MARK)? as usize;
        let (at, _) = self
            .text
            .get(from..)?
            .char_indices()
            .nth(offset as usize % MARK)?;
        Some(from + at)
    }
    /// The character that starts at `byte`, or the text's length for its end.
    fn char_at(&self, byte: usize) -> u32 {
        let mark = self
            .marks
            .partition_point(|m| *m as usize <= byte)
            .saturating_sub(1);
        let from = self.marks.get(mark).map_or(0, |m| *m as usize);
        let more = self.text.get(from..byte).map_or(0, |t| t.chars().count());
        (mark * MARK + more) as u32
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn len(&self) -> u32 {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn contents(&self, start: u32, end: u32) -> Option<&str> {
        let end = end.min(self.len());
        if start > end {
            return None;
        }
        self.text.get(self.byte(start)?..self.byte(end)?)
    }
    /// What the document has in a paragraph.
    fn text_of<'a>(&'a self, p: &'a Paragraph) -> &'a str {
        match &p.text {
            Some(text) => text,
            // It ends where the next one's line break is.
            None => {
                let rest = self.text.get(p.byte..).unwrap_or("");
                rest.split('\n').next().unwrap_or(rest)
            }
        }
    }
    pub fn offset(&self, pos: &Pos) -> Option<u32> {
        if pos.story != self.story {
            return None;
        }
        let p = self.paragraphs.get(*self.paths.get(&pos.path)?)?;
        Some(p.start + p.read_offset(self.text_of(p).get(..pos.off)?.chars().count() as u32))
    }
    pub fn position(&self, offset: u32) -> Option<Pos> {
        if offset > self.len() {
            return None;
        }
        let index = self
            .paragraphs
            .partition_point(|p| p.start <= offset)
            .saturating_sub(1);
        let p = self.paragraphs.get(index)?;
        let local = p.character((offset - p.start).min(p.len)).0 as usize;
        let text = self.text_of(p);
        let off = text
            .char_indices()
            .nth(local)
            .map(|(i, _)| i)
            .unwrap_or(text.len());
        Some(Pos {
            story: self.story,
            path: p.path.clone(),
            off,
        })
    }
    pub fn paragraph(&self, offset: u32) -> Option<(u32, u32)> {
        if offset > self.len() {
            return None;
        }
        let i = self
            .paragraphs
            .partition_point(|p| p.start <= offset)
            .saturating_sub(1);
        let p = self.paragraphs.get(i)?;
        Some((
            p.start,
            self.paragraphs.get(i + 1).map_or(self.len(), |p| p.start),
        ))
    }
    fn paragraph_at(&self, offset: u32) -> Option<&Paragraph> {
        let i = self.paragraphs.partition_point(|p| p.start <= offset);
        self.paragraphs.get(i.checked_sub(1)?)
    }
    /// The words read for the image at `offset`, or the label of a list: assistive technology
    /// takes them as a unit, as the image is one character in the document and the label none.
    fn image(&self, offset: u32) -> Option<(u32, u32)> {
        let p = self.paragraph_at(offset)?;
        let (a, b) = p.character(offset - p.start).1?;
        Some((p.start + a, p.start + b))
    }
    pub fn character(&self, offset: u32) -> Option<(u32, u32)> {
        if offset > self.len() {
            None
        } else if let Some(image) = self.image(offset) {
            Some(image)
        } else {
            Some((offset, offset.saturating_add(1).min(self.len())))
        }
    }
    pub fn word(&self, offset: u32) -> Option<(u32, u32)> {
        if let Some(image) = self.image(offset) {
            return Some(image);
        }
        let (start, end) = self.paragraph(offset)?;
        let text = self.contents(start, end)?;
        let mut starts = vec![0];
        // The words come in order: count on from the one before.
        let (mut byte, mut chars) = (0, 0);
        starts.extend(text.unicode_word_indices().map(|(i, _)| {
            chars += text[byte..i].chars().count() as u32;
            byte = i;
            chars
        }));
        // So is the label of a list, and an image, whatever its description says.
        let p = self.paragraph_at(start)?;
        starts.retain(|n| *n == 0 || *n >= p.label);
        starts.push(p.label);
        for (at, len) in p.images.iter().filter(|(_, len)| *len > 0) {
            let a = p.read_offset(*at);
            starts.retain(|n| *n <= a || *n >= a + len);
            starts.extend([a, a + len]);
        }
        starts.sort_unstable();
        starts.dedup();
        let i = starts
            .partition_point(|n| *n <= offset - start)
            .saturating_sub(1);
        Some((
            start + starts[i],
            starts.get(i + 1).map_or(end, |n| start + n),
        ))
    }
    pub fn sentence(&self, offset: u32) -> Option<(u32, u32)> {
        let (start, end) = self.paragraph(offset)?;
        let text = self.contents(start, end)?;
        let label = self.paragraph_at(start)?.label;
        let mut from = start;
        let mut to = start;
        for (_, sentence) in text.split_sentence_bound_indices() {
            to += sentence.chars().count() as u32;
            // The number of a list isn't a sentence of its own, although it has a full stop.
            if to <= start + label {
                continue;
            }
            if offset < to {
                return Some((from, to));
            }
            from = to;
        }
        Some((from, end))
    }
    /// Visible soft-wrapped lines come from the same public layout API as caret
    /// navigation. The final line includes its paragraph separator, if present.
    pub fn line(&self, session: &mut Session, offset: u32) -> Option<(u32, u32)> {
        let pos = self.position(offset)?;
        let (a, b, last) = session.layout().line_span(&pos, session.page_hint)?;
        // The label of a list is at the start of the first line.
        let start = if a.off == 0 {
            self.paragraph(self.offset(&a)?)?.0
        } else {
            self.offset(&a)?
        };
        let mut end = self.offset(&b)?;
        if last && end < self.len() {
            end += 1;
        }
        Some((start, end))
    }
    pub fn selection(&self, session: &Session) -> Option<(u32, u32)> {
        let ends = session.sel_ends();
        let a = self.offset(&ends.anchor)?;
        let b = self.offset(&ends.focus)?;
        (a != b).then_some((a.min(b), a.max(b)))
    }
    /// The formatting of the text at `offset`, by AT-SPI's names, and how far it goes. The last
    /// run of a paragraph has its separator too, so that only the end of the text has no length.
    pub fn attributes(&self, doc: &Document, offset: u32) -> Option<(u32, u32, Attributes)> {
        let (from, until) = self.paragraph(offset)?;
        let read = self.paragraph_at(offset)?;
        let p = doc.para(self.story, &read.path)?;
        let style = p.props.style.as_deref();
        let common = paragraph_attributes(doc, &p.props);
        let all = |props: &CharProps| {
            let mut all = character_attributes(&doc.styles.resolve_char(style, props));
            all.extend(common.iter().cloned());
            all
        };
        let mut found: Option<(u32, u32, Attributes)> = None;
        let (mut byte, mut chars) = (0, 0);
        for (range, props) in p.run_ranges() {
            chars += p.text.get(byte..range.end)?.chars().count() as u32;
            byte = range.end;
            let end = (from + read.read_offset(chars)).min(until);
            let start = found.as_ref().map_or(from, |f| f.1);
            if end <= start {
                continue;
            }
            let here = all(props);
            match &mut found {
                Some(f) if f.2 == here => f.1 = end,
                // The run before has the offset.
                Some(f) if f.1 > offset => return found,
                _ => found = Some((start, end, here)),
            }
        }
        let mut found = found.unwrap_or_else(|| (from, until, all(&p.mark)));
        found.1 = until;
        Some(found)
    }
    /// [`Self::change`], for a reader that says what is new, with the caret at `caret`. A new
    /// item in a list renumbers the ones after it, and the smallest change then has the number of
    /// the next one. Only the item is told when nothing else moves: readers take the text again
    /// each time.
    pub fn change_to_tell(&self, next: &Self, caret: u32) -> Option<Change> {
        let change = self.change(next)?;
        if let Some(p) = next.paragraph_at(caret)
            && p.label > 0
            && (p.start.saturating_sub(1)..=p.start + p.label).contains(&change.start)
            && next.paragraphs.len() == self.paragraphs.len() + 1
            && next.len() == self.len() + p.label + 1
        {
            return Some(Change {
                start: p.start - 1,
                old_end: p.start - 1,
                new_end: p.start + p.label,
            });
        }
        Some(change)
    }
    /// Smallest single replacement in character units. Deletion is notified
    /// while the old snapshot is readable, insertion after installing the new one.
    pub fn change(&self, next: &Self) -> Option<Change> {
        if self.text == next.text {
            return None;
        }
        let (old, new) = (self.text.as_bytes(), next.text.as_bytes());
        let same = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        // A character that only begins the same is a different one.
        let start = self.text.floor_char_boundary(same);
        let same = old[start..]
            .iter()
            .rev()
            .zip(new[start..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let prefix = self.char_at(start);
        let first = self.text.ceil_char_boundary(old.len() - same);
        let suffix = self.len() - self.char_at(first);
        Some(Change {
            start: prefix,
            old_end: self.len() - suffix,
            new_end: next.len() - suffix,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(text: &str) -> TextIndex {
        TextIndex::new(&Document::from_text(text), StoryRef::Body)
    }
    /// The change as the characters say it, one by one.
    fn slow_change(a: &str, b: &str) -> Option<Change> {
        let (a, b): (Vec<_>, Vec<_>) = (a.chars().collect(), b.chars().collect());
        if a == b {
            return None;
        }
        let prefix = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
        let suffix = a[prefix..]
            .iter()
            .rev()
            .zip(b[prefix..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        Some(Change {
            start: prefix as u32,
            old_end: (a.len() - suffix) as u32,
            new_end: (b.len() - suffix) as u32,
        })
    }
    #[test]
    fn changes_are_counted_in_whole_characters() {
        let texts = [
            "",
            "a",
            "aa",
            "é",
            "è",
            "aé",
            "éa",
            "aéa",
            "aèa",
            "ñé\nñè",
            "ñè\nñé",
            "🙂",
            "🙃",
            "a🙂b",
            "a🙃b",
            "ab",
            "línea\notra línea",
            "línea\n\notra línea",
        ];
        for a in texts {
            for b in texts {
                let (a, b) = (index(a), index(b));
                assert_eq!(a.change(&b), slow_change(a.text(), b.text()));
            }
        }
    }
    #[test]
    fn plain_and_special_paragraphs_have_the_same_positions() {
        let mut doc = Document::from_text("Año\nuno dos\nfin");
        let p = Path::top(1);
        doc.para_mut(StoryRef::Body, &p)
            .unwrap()
            .insert_text(3, "\u{000b}", &Default::default())
            .unwrap();
        let read = TextIndex::new(&doc, StoryRef::Body);
        assert_eq!(read.text(), "Año\nuno\n dos\nfin");
        assert_eq!(read.len(), read.text().chars().count() as u32);
        let end = Pos {
            story: StoryRef::Body,
            path: Path::top(2),
            off: 0,
        };
        assert_eq!(read.contents(read.offset(&end).unwrap(), 99), Some("fin"));
    }
    fn at(paragraph: usize, off: usize) -> Pos {
        Pos {
            story: StoryRef::Body,
            path: Path::top(paragraph),
            off,
        }
    }
    #[test]
    fn bookmarks_are_not_read() {
        let mut doc = Document::from_text("uno dos\nfin");
        let p = doc.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
        let name = String::from("aquí");
        let end = InlineObject::BookmarkEnd { name: name.clone() };
        p.insert_object(7, end, &Default::default()).unwrap();
        let start = InlineObject::BookmarkStart { name };
        p.insert_object(4, start, &Default::default()).unwrap();
        let read = TextIndex::new(&doc, StoryRef::Body);
        assert_eq!(read.text(), "uno dos\nfin");
        // Before and after the mark is the same place in what is read.
        let mark = OBJ.len_utf8();
        assert_eq!(read.offset(&at(0, 4)), Some(4));
        assert_eq!(read.offset(&at(0, 4 + mark)), Some(4));
        assert_eq!(read.offset(&at(0, 5 + mark)), Some(5));
        assert_eq!(read.offset(&at(0, 7 + 2 * mark)), Some(7));
        assert_eq!(read.offset(&at(1, 1)), Some(9));
        assert_eq!(read.position(3), Some(at(0, 3)));
        assert_eq!(read.position(5), Some(at(0, 5 + mark)));
        assert_eq!(read.position(9), Some(at(1, 1)));
        assert_eq!(read.word(5), Some((4, 8)));
        assert_eq!(read.character(4), Some((4, 5)));
    }
    #[test]
    fn formatting_goes_through_the_whole_text() {
        let mut doc = Document::from_text("uno dos\n\nfin");
        let p = doc.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
        let bold = CharProps {
            bold: Some(true),
            ..Default::default()
        };
        p.insert_text(4, "más ", &bold).unwrap();
        p.props.style = Some("Title".into());
        let read = TextIndex::new(&doc, StoryRef::Body);
        let weight = |offset| {
            let (a, b, all) = read.attributes(&doc, offset).unwrap();
            let value = |name| all.iter().find(|(n, _)| *n == name).unwrap().1.clone();
            (a, b, value("weight"), value("paragraph-style"))
        };
        let run = |a, b, weight: &str, style: &str| (a, b, weight.into(), style.into());
        assert_eq!(weight(0), run(0, 4, "400", "Title"));
        assert_eq!(weight(4), run(4, 8, "700", "Title"));
        assert_eq!(weight(8), run(8, 12, "400", "Title"));
        assert_eq!(weight(11), run(8, 12, "400", "Title"));
        assert_eq!(weight(12), run(12, 13, "400", "Normal"));
        // A screen reader goes from run to run: each one must go on.
        let mut offset = 0;
        while offset < read.len() {
            let (from, to, _) = read.attributes(&doc, offset).unwrap();
            assert!(from <= offset && to > offset);
            offset = to;
        }
        assert!(read.attributes(&doc, read.len()).is_some());
        assert!(index("").attributes(&Document::from_text(""), 0).is_some());
    }
    #[test]
    fn lists_are_read_with_their_numbers() {
        use wordcraft_doc::ListKind;
        let mut doc = Document::from_text("Compra\nLeche. Entera\nPan\nfin");
        let numbering = Arc::make_mut(&mut doc.numbering);
        let (numbers, bullets) = (
            numbering.add_list(ListKind::Numbered),
            numbering.add_list(ListKind::Bullet),
        );
        for (n, num) in [(1, numbers), (2, numbers), (3, bullets)] {
            let p = doc.para_mut(StoryRef::Body, &Path::top(n)).unwrap();
            p.props.numbering = Some(NumRef { num, level: 0 });
        }
        let read = TextIndex::new(&doc, StoryRef::Body);
        assert_eq!(read.text(), "Compra\n1. Leche. Entera\n2. Pan\n• fin");
        // The caret is never in the number: its characters are the start of the text.
        assert_eq!(read.offset(&at(1, 0)), Some(10));
        assert_eq!(read.offset(&at(3, 3)), Some(36));
        for offset in 7..=10 {
            assert_eq!(read.position(offset), Some(at(1, 0)));
        }
        assert_eq!(read.position(11), Some(at(1, 1)));
        for offset in 7..10 {
            assert_eq!(read.character(offset), Some((7, 10)));
            assert_eq!(read.word(offset), Some((7, 10)));
        }
        assert_eq!(read.character(10), Some((10, 11)));
        assert_eq!(read.word(10), Some((10, 17)));
        assert_eq!(read.sentence(7), Some((7, 17)));
        assert_eq!(read.sentence(10), Some((7, 17)));
        assert_eq!(read.sentence(18), Some((17, 24)));
        assert_eq!(read.attributes(&doc, 7).map(|a| (a.0, a.1)), Some((7, 24)));
        // A new item in the middle is told with its own number, not with the next one's.
        for (item, off, new) in [
            (1, 13, "\n2. "),
            (1, 2, "\n2. "),
            (1, 0, "\n2. "),
            (2, 3, "\n3. "),
        ] {
            let mut more = doc.clone();
            let caret = more.split_paragraph(&at(item, off)).unwrap();
            let more = TextIndex::new(&more, StoryRef::Body);
            let caret = more.offset(&caret).unwrap();
            let change = read.change_to_tell(&more, caret).unwrap();
            assert_eq!(change.start, change.old_end);
            assert_eq!(more.contents(change.start, change.new_end), Some(new));
        }
        // With something that isn't read after the label.
        let p = doc.para_mut(StoryRef::Body, &Path::top(2)).unwrap();
        let name = String::from("x");
        let mark = InlineObject::BookmarkStart { name };
        p.insert_object(1, mark, &Default::default()).unwrap();
        let read = TextIndex::new(&doc, StoryRef::Body);
        assert_eq!(read.position(28), Some(at(2, 1 + OBJ.len_utf8())));
        assert_eq!(read.offset(&at(2, 1 + OBJ.len_utf8())), Some(28));
    }
    #[test]
    fn the_place_of_the_caret_is_told_when_it_changes() {
        let place = |heading, cell| Place {
            paragraph: Some(Path::top(0)),
            heading,
            cell,
            selected_cells: 0,
        };
        let plain = place(None, None);
        let cell = |row, column| place(None, Some((Path::top(1), [3, 2, row, column])));
        assert_eq!(plain.news(&plain), None);
        let heading = place(Some(1), None);
        assert_eq!(heading.news(&plain).as_deref(), Some("Heading level 1"));
        assert_eq!(heading.news(&heading), None);
        assert_eq!(
            cell(1, 1).news(&plain).as_deref(),
            Some("Table, rows: 3, columns: 2. Row 1, column 1")
        );
        let next = cell(1, 2).news(&cell(1, 1));
        assert_eq!(next.as_deref(), Some("Row 1, column 2"));
        assert_eq!(
            plain.news(&cell(1, 2)).as_deref(),
            Some("Outside the table")
        );
    }
}
