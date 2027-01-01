//! Citations, their sources and the bibliography, through the engine's commands.
use serde_json::json;
use wordcraft_doc::{Pos, Source, StoryRef};
use wordcraft_engine::{
    Session,
    cmd::citations::{self, CiteField, CiteRef},
};

fn run(s: &mut Session, command: &str, args: serde_json::Value) -> Result<(), String> {
    s.run(command, &args).map(|_| ()).map_err(|e| e.to_string())
}

/// The citation at the caret.
pub fn at_caret(s: &Session) -> Option<CiteField> {
    citations::citation_at(s, &s.sel.focus).map(|(_, field)| field)
}

/// What a list of sources says of one.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub tag: String,
    pub title: String,
    /// Its authors and year.
    pub detail: String,
    /// How often the document cites it.
    pub cited: usize,
}

/// The document's sources, by author.
pub fn entries(s: &Session) -> Vec<Entry> {
    let counts = citations::citation_counts(&s.doc);
    let mut entries: Vec<Entry> = s
        .doc
        .sources
        .iter()
        .map(|source| Entry {
            tag: source.tag.clone(),
            title: source.title.trim().to_string(),
            detail: citations::source_label(s, &source.tag),
            cited: counts.get(&source.tag).copied().unwrap_or(0),
        })
        .collect();
    entries.sort_by_cached_key(|e| {
        let who = if e.detail.is_empty() {
            &e.title
        } else {
            &e.detail
        };
        (who.to_lowercase(), e.title.to_lowercase())
    });
    entries
}

pub fn source(s: &Session, tag: &str) -> Option<Source> {
    s.doc.sources.iter().find(|x| x.tag == tag).cloned()
}

/// Insert a citation of `items` at the caret, or make them those of the citation there.
pub fn cite(s: &mut Session, items: &[CiteRef], edit: bool) -> Result<(), String> {
    run(
        s,
        "references.citation",
        json!({"items": items, "edit": edit}),
    )
}

/// Add a source, or change the one with its tag. Returns its tag.
pub fn save_source(s: &mut Session, source: &Source) -> Result<String, String> {
    let before: Vec<String> = s.doc.sources.iter().map(|x| x.tag.clone()).collect();
    let mut value = serde_json::to_value(source).map_err(|e| e.to_string())?;
    // Left out, it would mean that those fields stay as they were.
    value["more"] = json!(source.more);
    run(s, "references.sources", json!({"add": value}))?;
    let added = s
        .doc
        .sources
        .iter()
        .find(|x| !before.contains(&x.tag))
        .map(|x| x.tag.clone());
    Ok(added.unwrap_or_else(|| source.tag.clone()))
}

pub fn remove_source(s: &mut Session, tag: &str) -> Result<(), String> {
    run(s, "references.sources", json!({"remove": tag}))
}

pub fn has_bibliography(s: &Session) -> bool {
    citations::bibliography_at(s).is_some()
}

/// Whether `pos` is in the bibliography.
pub fn in_bibliography(s: &Session, pos: &Pos) -> bool {
    pos.story == StoryRef::Body
        && !s.doc.sources.is_empty()
        && s.doc.field_ranges(StoryRef::Body).iter().any(|r| {
            r.instr.trim_start().starts_with("BIBLIOGRAPHY") && r.start <= *pos && *pos <= r.end
        })
}

pub fn insert_bibliography(s: &mut Session) -> Result<(), String> {
    run(s, "references.bibliography", json!({}))
}

/// Write every citation and the bibliography again from the sources.
pub fn update(s: &mut Session) -> Result<(), String> {
    let style = s.bib_style.clone();
    set_style(s, &style)
}

/// The styles to choose from: the engine's name of each and the one people know it by.
pub fn styles() -> Vec<(&'static str, String)> {
    let label = |name: &str| match name {
        "APA" => "APA 7".to_string(),
        "MLA" => "MLA 9".to_string(),
        "ISO 690 (author-date)" => wordcraft_gnome::t!("ISO 690 (author and date)").to_string(),
        "ISO 690 (numerical)" => wordcraft_gnome::t!("ISO 690 (numbers)").to_string(),
        "GOST (name sort)" => wordcraft_gnome::t!("GOST (by author)").to_string(),
        "GOST (title sort)" => wordcraft_gnome::t!("GOST (by title)").to_string(),
        name => name.to_string(),
    };
    citations::STYLES
        .iter()
        .map(|st| (st.name, label(st.name)))
        .collect()
}

/// The document's style, when it is someone else's: its citations keep their text until another
/// is chosen.
pub fn foreign_style(s: &Session) -> Option<String> {
    let name = s.doc.settings.bib_style.as_deref()?.trim();
    (!name.is_empty() && citations::find_style(name).is_none()).then(|| name.to_string())
}

pub fn set_style(s: &mut Session, name: &str) -> Result<(), String> {
    run(s, "references.citationStyle", json!({"style": name}))
}

/// Whether the style shows who wrote a source in the text, so that it can be left out.
pub fn shows_author(s: &Session) -> bool {
    !citations::style(&s.bib_style).numbered()
}

/// A kind of source, with what it is asked for.
pub struct Kind {
    pub id: &'static str,
    pub label: &'static str,
    /// What most need, and what some do.
    pub main: &'static [&'static str],
    pub more: &'static [&'static str],
}

/// The kinds of source, the ones cited most first. Fields are those of [`Source`], and with a
/// capital those in its `more`.
pub fn kinds() -> Vec<Kind> {
    let kind = |id, label, main, more| Kind {
        id,
        label,
        main,
        more,
    };
    vec![
        kind(
            "book",
            wordcraft_gnome::t!("Book"),
            &["author", "title", "year", "publisher", "city"],
            &["edition", "volume", "editor", "translator", "doi", "url"],
        ),
        kind(
            "bookSection",
            wordcraft_gnome::t!("Book Chapter"),
            &[
                "author",
                "title",
                "BookTitle",
                "editor",
                "year",
                "pages",
                "publisher",
                "city",
            ],
            &["edition", "volume", "doi", "url"],
        ),
        kind(
            "article",
            wordcraft_gnome::t!("Journal Article"),
            &[
                "author", "title", "journal", "year", "volume", "issue", "pages",
            ],
            &["month", "doi", "url"],
        ),
        kind(
            "periodical",
            wordcraft_gnome::t!("Newspaper or Magazine Article"),
            &[
                "author",
                "title",
                "PeriodicalTitle",
                "year",
                "month",
                "day",
                "pages",
            ],
            &["volume", "issue", "url"],
        ),
        kind(
            "website",
            wordcraft_gnome::t!("Web Page"),
            &[
                "author",
                "title",
                "InternetSiteTitle",
                "url",
                "year",
                "month",
                "day",
                "accessed",
            ],
            &[],
        ),
        kind(
            "thesis",
            wordcraft_gnome::t!("Thesis"),
            &["author", "title", "year", "ThesisType", "Institution"],
            &["city", "doi", "url"],
        ),
        kind(
            "report",
            wordcraft_gnome::t!("Report"),
            &["author", "title", "year", "ThesisType", "Institution"],
            &["city", "doi", "url"],
        ),
        kind(
            "conference",
            wordcraft_gnome::t!("Conference Paper"),
            &[
                "author",
                "title",
                "ConferenceName",
                "year",
                "pages",
                "publisher",
                "city",
            ],
            &["editor", "doi", "url"],
        ),
        kind(
            "other",
            wordcraft_gnome::t!("Other"),
            &["author", "title", "year", "publisher", "city"],
            &["Medium", "month", "day", "doi", "url"],
        ),
    ]
}

/// The name of a field in the form of `kind`.
pub fn field_label(kind: &str, field: &str) -> &'static str {
    match (kind, field) {
        (_, "author") => wordcraft_gnome::t!("Author"),
        ("bookSection", "title") => wordcraft_gnome::t!("Chapter Title"),
        (_, "title") => wordcraft_gnome::t!("Title"),
        (_, "year") => wordcraft_gnome::t!("Year"),
        (_, "month") => wordcraft_gnome::t!("Month"),
        (_, "day") => wordcraft_gnome::t!("Day"),
        (_, "publisher") => wordcraft_gnome::t!("Publisher"),
        (_, "city") => wordcraft_gnome::t!("City"),
        (_, "edition") => wordcraft_gnome::t!("Edition"),
        (_, "volume") => wordcraft_gnome::t!("Volume"),
        (_, "issue") => wordcraft_gnome::t!("Issue"),
        (_, "pages") => wordcraft_gnome::t!("Pages"),
        (_, "editor") => wordcraft_gnome::t!("Editor"),
        (_, "translator") => wordcraft_gnome::t!("Translator"),
        (_, "journal") => wordcraft_gnome::t!("Journal"),
        (_, "url") => wordcraft_gnome::t!("Web Address"),
        (_, "accessed") => wordcraft_gnome::t!("Date Visited (Year-Month-Day)"),
        (_, "BookTitle") => wordcraft_gnome::t!("Book Title"),
        (_, "PeriodicalTitle") => wordcraft_gnome::t!("Newspaper or Magazine"),
        (_, "InternetSiteTitle") => wordcraft_gnome::t!("Website"),
        (_, "ConferenceName") => wordcraft_gnome::t!("Conference"),
        ("thesis", "ThesisType") => wordcraft_gnome::t!("Kind of Thesis"),
        (_, "ThesisType") => wordcraft_gnome::t!("Kind of Report"),
        ("thesis", "Institution") => wordcraft_gnome::t!("University"),
        (_, "Institution") => wordcraft_gnome::t!("Institution"),
        (_, "Medium") => wordcraft_gnome::t!("Medium"),
        _ => "DOI",
    }
}

/// A source's text in `field`.
pub fn field(source: &Source, field: &str) -> String {
    match field {
        "author" => &source.author,
        "title" => &source.title,
        "year" => &source.year,
        "month" => &source.month,
        "day" => &source.day,
        "publisher" => &source.publisher,
        "city" => &source.city,
        "edition" => &source.edition,
        "volume" => &source.volume,
        "issue" => &source.issue,
        "pages" => &source.pages,
        "editor" => &source.editor,
        "translator" => &source.translator,
        "journal" => &source.journal,
        "url" => &source.url,
        "accessed" => &source.accessed,
        "doi" => &source.doi,
        key => return source.more.get(key).cloned().unwrap_or_default(),
    }
    .clone()
}

pub fn set_field(source: &mut Source, field: &str, text: &str) {
    let text = text.trim().to_string();
    let slot = match field {
        "author" => &mut source.author,
        "title" => &mut source.title,
        "year" => &mut source.year,
        "month" => &mut source.month,
        "day" => &mut source.day,
        "publisher" => &mut source.publisher,
        "city" => &mut source.city,
        "edition" => &mut source.edition,
        "volume" => &mut source.volume,
        "issue" => &mut source.issue,
        "pages" => &mut source.pages,
        "editor" => &mut source.editor,
        "translator" => &mut source.translator,
        "journal" => &mut source.journal,
        "url" => &mut source.url,
        "accessed" => &mut source.accessed,
        "doi" => &mut source.doi,
        key => {
            if text.is_empty() {
                source.more.remove(key);
            } else {
                source.more.insert(key.to_string(), text);
            }
            return;
        }
    };
    *slot = text;
}

/// The kind of `source` in [`kinds`]. Word writes a thesis as a report of that kind.
pub fn kind_of(source: &Source) -> usize {
    let id = if source.kind == "report" && citations::is_thesis(source) {
        "thesis"
    } else if source.kind.is_empty() {
        "book"
    } else {
        source.kind.as_str()
    };
    let kinds = kinds();
    kinds
        .iter()
        .position(|k| k.id == id)
        .unwrap_or(kinds.len() - 1)
}

/// Make `source` one of kind `id`.
pub fn set_kind(source: &mut Source, id: &str) {
    source.kind = if id == "thesis" { "report" } else { id }.to_string();
    if id == "thesis" && !citations::is_thesis(source) {
        source.more.insert(
            "ThesisType".into(),
            wordcraft_gnome::t!("Doctoral thesis").into(),
        );
    }
}
