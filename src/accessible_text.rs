//! Read-only character/position index for assistive technology. WordCraft owns
//! all editing, selection, undo and pagination; there is no second text buffer.
use std::{collections::BTreeMap, sync::Arc};
use unicode_segmentation::UnicodeSegmentation;
use wordcraft_doc::{
    Document, Path, Pos, StoryRef,
    para::{InlineObject, OBJ},
};
use wordcraft_engine::Session;

#[derive(Clone, Debug)]
struct Paragraph {
    path: Path,
    text: Arc<str>,
    start: u32,
    len: u32,
    // Images read as words: their character in the paragraph and how many are read instead.
    images: Vec<(u32, u32)>,
}
impl Paragraph {
    /// Where the paragraph's character `n` starts in the text that is read.
    fn read_offset(&self, n: u32) -> u32 {
        n + self
            .images
            .iter()
            .take_while(|(at, _)| *at < n)
            .map(|(_, len)| len - 1)
            .sum::<u32>()
    }
    /// The paragraph's character at `read`, and the image's range when it is one.
    fn character(&self, read: u32) -> (u32, Option<(u32, u32)>) {
        let mut extra = 0;
        for (at, len) in &self.images {
            let start = at + extra;
            if read < start {
                break;
            }
            if read < start + len {
                return (*at, Some((start, start + len)));
            }
            extra += len - 1;
        }
        (read - extra, None)
    }
}

/// What is read in the place of an image. A decorative one keeps its silent object mark.
fn image_text(object: &InlineObject) -> Option<String> {
    if !matches!(object, InlineObject::Image { .. }) || object.is_decorative() {
        return None;
    }
    let description = object
        .alt_text()
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    Some(if description.is_empty() {
        format!("[{}]", crate::t!("Image without a description"))
    } else {
        format!("[{}: {description}]", crate::t!("Image"))
    })
}

#[derive(Clone, Debug)]
pub struct TextIndex {
    story: StoryRef,
    text: String,
    // UTF-8 byte boundaries for AT-SPI's Unicode character offsets, including EOF.
    bytes: Vec<u32>,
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
            bytes: vec![0],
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
        for path in doc.para_paths(story) {
            let Some(p) = doc.para(story, &path) else {
                continue;
            };
            if !out.paragraphs.is_empty() {
                out.text.push('\n');
                count += 1;
            }
            let start = count;
            let mut images = Vec::new();
            // Most paragraphs are read as they are. The whole document is read again on
            // every key, so they are taken in one piece.
            let special = |c: char| matches!(c, OBJ | '\0' | '\u{000b}' | '\u{000c}' | '\u{000e}');
            let plain = !p.text.contains(special);
            if plain {
                out.text.push_str(&p.text);
                count += p.text.chars().count() as u32;
            }
            let walked = if plain { "" } else { p.text.as_str() };
            for (at, (off, ch)) in walked.char_indices().enumerate() {
                if ch == OBJ
                    && let Some(text) = p.object_at(off).and_then(image_text)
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
                text: Arc::from(p.text.as_str()),
                start,
                len: count - start,
                images,
            });
        }
        out.bytes = Vec::with_capacity(count as usize + 1);
        out.bytes
            .extend(out.text.char_indices().map(|(i, _)| i as u32));
        out.bytes.push(out.text.len() as u32);
        out
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn len(&self) -> u32 {
        self.bytes.len().saturating_sub(1) as u32
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn contents(&self, start: u32, end: u32) -> Option<&str> {
        let end = end.min(self.len());
        if start > end {
            return None;
        }
        self.text
            .get(*self.bytes.get(start as usize)? as usize..*self.bytes.get(end as usize)? as usize)
    }
    pub fn offset(&self, pos: &Pos) -> Option<u32> {
        if pos.story != self.story {
            return None;
        }
        let p = self.paragraphs.get(*self.paths.get(&pos.path)?)?;
        Some(p.start + p.read_offset(p.text.get(..pos.off)?.chars().count() as u32))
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
        let off = p
            .text
            .char_indices()
            .nth(local)
            .map(|(i, _)| i)
            .unwrap_or(p.text.len());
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
    /// The words read for the image at `offset`: assistive technology takes them as a unit,
    /// as the image is one character in the document.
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
        let base = self.bytes[start as usize] as usize;
        starts.extend(text.unicode_word_indices().filter_map(|(i, _)| {
            self.bytes
                .binary_search(&((base + i) as u32))
                .ok()
                .map(|n| n as u32 - start)
        }));
        // An image is a word of its own, whatever its description says.
        let p = self.paragraph_at(start)?;
        for (at, len) in &p.images {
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
        let mut from = start;
        for (_, sentence) in text.split_sentence_bound_indices() {
            let to = from + sentence.chars().count() as u32;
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
        let start = self.offset(&a)?;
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
    /// Smallest single replacement in character units. Deletion is notified
    /// while the old snapshot is readable, insertion after installing the new one.
    pub fn change(&self, next: &Self) -> Option<Change> {
        if self.text == next.text {
            return None;
        }
        let (old, new) = (self.text.as_bytes(), next.text.as_bytes());
        let same = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        // A character that only begins the same is a different one.
        let prefix = self.bytes.partition_point(|b| *b as usize <= same) - 1;
        let start = self.bytes[prefix] as usize;
        let same = old[start..]
            .iter()
            .rev()
            .zip(new[start..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let first = self
            .bytes
            .partition_point(|b| (*b as usize) < old.len() - same);
        let suffix = self.len() - first as u32;
        let prefix = prefix as u32;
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
}
