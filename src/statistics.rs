//! Word and character counts, read from the document without changing it.
use wordcraft_doc::{StoryRef, count_chars, count_chars_no_spaces, count_words};
use wordcraft_engine::Session;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub words: usize,
    pub characters: usize,
    pub characters_no_spaces: usize,
    pub paragraphs: usize,
}

impl Counts {
    fn new(text: &str, words: usize) -> Self {
        Self {
            words,
            characters: count_chars(text),
            characters_no_spaces: count_chars_no_spaces(text),
            paragraphs: text.lines().filter(|line| !line.trim().is_empty()).count(),
        }
    }
}

/// The body, footnotes, endnotes and text boxes, without headers and footers.
pub fn document(session: &Session) -> Counts {
    let stories = session.doc.counted_stories();
    let text: Vec<_> = stories
        .iter()
        .map(|story: &StoryRef| session.doc.plain_text(*story))
        .collect();
    // The engine also counts numbered list labels as words, as Word does.
    let words = stories
        .iter()
        .map(|story| session.doc.story_word_count(*story))
        .sum();
    Counts::new(&text.join("\n"), words)
}

/// The selected text, or `None` with only a caret or a selected object.
pub fn selection(session: &Session) -> Option<Counts> {
    if session.sel.is_collapsed()
        || wordcraft_engine::cmd::objects::object_selection(session).is_some()
    {
        return None;
    }
    let text = session.selected_text();
    Some(Counts::new(&text, count_words(&text)))
}
