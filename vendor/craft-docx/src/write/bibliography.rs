use super::{Document, W};
use crate::bibliography::{MORE_ROLES, MORE_TEXTS, NAMESPACE, Original, source};
use crate::xml::El;
use craft_wordmodel::Source;

fn to_source_type(kind: &str) -> &str {
    match kind.to_ascii_lowercase().as_str() {
        "book" => "Book",
        "booksection" | "chapter" => "BookSection",
        "article" | "journal" | "journalarticle" => "JournalArticle",
        "periodical" | "articleinaperiodical" => "ArticleInAPeriodical",
        "website" | "site" | "internetsite" => "InternetSite",
        "documentfrominternetsite" => "DocumentFromInternetSite",
        "electronicsource" => "ElectronicSource",
        "report" => "Report",
        "conference" | "proceedings" | "conferenceproceedings" => "ConferenceProceedings",
        "case" => "Case",
        "art" => "Art",
        "film" => "Film",
        "interview" => "Interview",
        "patent" => "Patent",
        "performance" => "Performance",
        "soundrecording" => "SoundRecording",
        "standard" => "Standard",
        "thesis" => "Thesis",
        "other" | "misc" => "Misc",
        _ => "Book",
    }
}

pub(crate) fn from_source_type(st: &str) -> String {
    match st.trim() {
        "Book" | "book" => "book".into(),
        "BookSection" | "booksection" => "bookSection".into(),
        "JournalArticle" | "journalarticle" | "article" => "article".into(),
        "ArticleInAPeriodical" | "articleinaperiodical" => "periodical".into(),
        "InternetSite" | "internetsite" | "website" => "website".into(),
        "DocumentFromInternetSite" | "documentfrominternetsite" => "website".into(),
        "ElectronicSource" | "electronicsource" => "electronicsource".into(),
        "Report" | "report" => "report".into(),
        "ConferenceProceedings" | "conferenceproceedings" => "conference".into(),
        "Case" | "case" => "case".into(),
        "SoundRecording" | "soundrecording" => "soundrecording".into(),
        "Film" | "film" => "film".into(),
        "Interview" | "interview" => "interview".into(),
        "Patent" | "patent" => "patent".into(),
        "Performance" | "performance" => "performance".into(),
        "Standard" | "standard" => "standard".into(),
        "Thesis" | "thesis" => "thesis".into(),
        "Misc" | "misc" => "other".into(),
        "" => "book".into(),
        other => other.to_ascii_lowercase(),
    }
}

/// The type a `b:Source` element says.
fn source_type(el: &El) -> String {
    el.child("b:SourceType").map(El::text).unwrap_or_default()
}

/// The styles as Word knows them: ours, its name, its style sheet and that one's version. Word
/// finds the style sheet by its file name. It has none of APA's seventh edition: its sixth goes
/// with our version, and it writes the citations again only when asked to.
const WORD_STYLES: &[(&str, &str, &str, &str)] = &[
    ("APA", "APA", "\\APASixthEditionOfficeOnline.xsl", "7"),
    ("APA 6", "APA", "\\APASixthEditionOfficeOnline.xsl", "6"),
    ("Chicago", "Chicago", "\\CHICAGO.XSL", "16"),
    ("GB/T 7714", "GB7714", "\\GB.XSL", "2005"),
    ("GOST (name sort)", "GOST - Name Sort", "\\GostName.XSL", "2003"),
    ("GOST (title sort)", "GOST - Title Sort", "\\GostTitle.XSL", "2003"),
    ("Harvard (Anglia)", "Harvard - Anglia", "\\HarvardAnglia2008OfficeOnline.xsl", "2008"),
    ("IEEE", "IEEE", "\\IEEE2006OfficeOnline.xsl", "2006"),
    ("ISO 690 (author-date)", "ISO 690 - First Element and Date", "\\ISO690.XSL", "1987"),
    ("ISO 690 (numerical)", "ISO 690 - Numerical Reference", "\\ISO690Nmerical.XSL", "1987"),
    ("MLA", "MLA", "\\MLASeventhEditionOfficeOnline.xsl", "7"),
    ("SIST02", "SIST02", "\\SIST02.XSL", "2003"),
    ("Turabian", "Turabian", "\\TURABIAN.XSL", "6"),
];

/// The document's citation style as Word has it; APA when it has none. A style of someone else's
/// has a style sheet of its own name.
fn bib_style(doc: &Document) -> Vec<(&'static str, String)> {
    let name = doc.settings.bib_style.as_deref().map(str::trim).filter(|n| !n.is_empty()).unwrap_or("APA");
    if let Some((_, word, file, version)) = WORD_STYLES.iter().find(|(ours, ..)| *ours == name) {
        return vec![("SelectedStyle", (*file).into()), ("StyleName", (*word).into()), ("Version", (*version).into())];
    }
    let file: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
    vec![("SelectedStyle", format!("\\{}.XSL", if file.is_empty() { "APA" } else { &file })), ("StyleName", name.into())]
}

fn write_name_list(w: &mut W, names: &str) {
    w.open("b:NameList", &[]);
    let persons: Vec<_> = names.split(';').map(str::trim).filter(|s| !s.is_empty()).collect();
    for a in persons {
        w.open("b:Person", &[]);
        // Parse "Last, First" or "Last, First Middle"
        let (last, first_middle) = match a.split_once(',') {
            Some((l, f)) => (l.trim(), f.trim()),
            None => (a, ""),
        };
        w.leaf("b:Last", &[], last);
        if !first_middle.is_empty() {
            let parts: Vec<&str> = first_middle.split_whitespace().collect();
            if let Some(first) = parts.first() {
                w.leaf("b:First", &[], first);
            }
            if let Some(slice) = parts.get(1..).filter(|s| !s.is_empty()) {
                let mid = slice.join(" ");
                w.leaf("b:Middle", &[], &mid);
            }
        }
        w.close("b:Person");
    }
    w.close("b:NameList");
}

fn split_accessed_date(s: &str) -> (Option<&str>, Option<&str>, Option<&str>) {
    let s = s.trim();
    if s.is_empty() {
        return (None, None, None);
    }
    let parts: Vec<&str> = if s.contains('-') {
        s.split('-').collect()
    } else if s.contains('/') {
        s.split('/').collect()
    } else {
        Vec::new()
    };
    if let [y, m, d] = parts.as_slice() {
        (Some(y.trim()), Some(m.trim()), Some(d.trim()))
    } else if let [y, m] = parts.as_slice() {
        (Some(y.trim()), Some(m.trim()), None)
    } else {
        (Some(s), None, None)
    }
}

/// The fields of a source that the model holds, and so writes itself.
const MODELLED: &[&str] = &[
    "Tag",
    "SourceType",
    "Author",
    "Editor",
    "Translator",
    "Title",
    "Year",
    "Month",
    "Day",
    "City",
    "Publisher",
    "JournalName",
    "Edition",
    "Volume",
    "Issue",
    "Pages",
    "URL",
    "Accessed",
    "YearAccessed",
    "MonthAccessed",
    "DayAccessed",
    "DOI",
    "StandardNumber",
];

/// Whether `src` is still the source `el` holds.
fn unchanged(src: &Source, el: &El) -> bool {
    source(el) == *src
}

/// What the original `el` says of a source that the model doesn't hold.
fn write_unmodelled(w: &mut W, el: &El) {
    for e in el.els().filter(|e| !MODELLED.contains(&e.local()) && !MORE_TEXTS.contains(&e.local())) {
        w.raw(&e.to_xml());
    }
}

/// The contributors of `src` in other roles than author, editor and translator (a book's author,
/// an interviewer, a performer…), and those of the original `el` that the model doesn't hold (a
/// role given to a company).
fn other_roles(src: &Source, el: Option<&El>) -> String {
    let was = el.map(source).unwrap_or_default();
    let kept = el.into_iter().flat_map(|e| e.children("b:Author")).flat_map(El::els);
    let mut out: String = kept
        .filter(|r| match r.local() {
            "Author" | "Editor" | "Translator" | "NameList" | "Person" => false,
            role => !src.more.contains_key(role) && !was.more.contains_key(role),
        })
        .map(El::to_xml)
        .collect();
    for role in MORE_ROLES {
        if let Some(names) = src.more.get(*role).filter(|n| !n.trim().is_empty()) {
            let name = format!("b:{role}");
            let mut w = W { s: String::new() };
            w.open(&name, &[]);
            write_name_list(&mut w, names);
            w.close(&name);
            out.push_str(&w.s);
        }
    }
    out
}

pub(super) fn bibliography_xml(doc: &Document) -> Vec<u8> {
    let style = bib_style(doc);
    let original = Original::of(doc);
    let kept = original.sources();
    let mut w = W::new();
    let mut attrs = original
        .style_attrs(doc.settings.bib_style.as_deref())
        .unwrap_or_else(|| style.iter().map(|(k, v)| (*k, v.as_str())).collect());
    attrs.extend([("xmlns:b", NAMESPACE), ("xmlns", NAMESPACE)]);
    w.open("b:Sources", &attrs);
    for src in &doc.sources {
        let was = kept.get(&src.tag).copied();
        if let Some(el) = was.filter(|el| unchanged(src, el)) {
            w.raw(&el.to_xml());
            continue;
        }
        w.open("b:Source", &[]);
        w.leaf("b:Tag", &[], &src.tag);
        // Two of Word's types are one here.
        let kind = was.map(source_type).filter(|k| from_source_type(k) == src.kind);
        w.leaf("b:SourceType", &[], kind.as_deref().unwrap_or_else(|| to_source_type(&src.kind)));
        // Author, Editor & Translator. A role holds a name list or a corporate name, not both (ECMA-376
        // `CT_NameOrCorporateType`), so a corporate author takes the author's place (#4848).
        let corporate = src.corporate.trim();
        let roles = other_roles(src, was);
        if !src.author.is_empty() || !corporate.is_empty() || !src.editor.is_empty() || !src.translator.is_empty() || !roles.is_empty() {
            w.open("b:Author", &[]);
            if !corporate.is_empty() {
                w.open("b:Author", &[]);
                w.leaf("b:Corporate", &[], corporate);
                w.close("b:Author");
            } else if !src.author.is_empty() {
                w.open("b:Author", &[]);
                write_name_list(&mut w, &src.author);
                w.close("b:Author");
            }
            if !src.editor.is_empty() {
                w.open("b:Editor", &[]);
                write_name_list(&mut w, &src.editor);
                w.close("b:Editor");
            }
            if !src.translator.is_empty() {
                w.open("b:Translator", &[]);
                write_name_list(&mut w, &src.translator);
                w.close("b:Translator");
            }
            w.raw(&roles);
            w.close("b:Author");
        }
        if !src.title.is_empty() {
            w.leaf("b:Title", &[], &src.title);
        }
        if !src.year.is_empty() {
            w.leaf("b:Year", &[], &src.year);
        }
        if !src.month.is_empty() {
            w.leaf("b:Month", &[], &src.month);
        }
        if !src.day.is_empty() {
            w.leaf("b:Day", &[], &src.day);
        }
        if !src.city.is_empty() {
            w.leaf("b:City", &[], &src.city);
        }
        if !src.publisher.is_empty() {
            w.leaf("b:Publisher", &[], &src.publisher);
        }
        if !src.journal.is_empty() {
            w.leaf("b:JournalName", &[], &src.journal);
        }
        if !src.edition.is_empty() {
            w.leaf("b:Edition", &[], &src.edition);
        }
        if !src.volume.is_empty() {
            w.leaf("b:Volume", &[], &src.volume);
        }
        if !src.issue.is_empty() {
            w.leaf("b:Issue", &[], &src.issue);
        }
        if !src.pages.is_empty() {
            w.leaf("b:Pages", &[], &src.pages);
        }
        if !src.url.is_empty() {
            w.leaf("b:URL", &[], &src.url);
        }
        if !src.accessed.is_empty() {
            let (y, m, d) = split_accessed_date(&src.accessed);
            if let Some(y) = y.filter(|s| !s.is_empty()) {
                w.leaf("b:YearAccessed", &[], y);
            }
            if let Some(m) = m.filter(|s| !s.is_empty()) {
                w.leaf("b:MonthAccessed", &[], m);
            }
            if let Some(d) = d.filter(|s| !s.is_empty()) {
                w.leaf("b:DayAccessed", &[], d);
            }
            w.leaf("b:Accessed", &[], &src.accessed);
        }
        if !src.doi.is_empty() {
            w.leaf("b:DOI", &[], &src.doi);
            w.leaf("b:StandardNumber", &[], &src.doi);
        }
        for name in MORE_TEXTS {
            if let Some(text) = src.more.get(*name).filter(|t| !t.trim().is_empty()) {
                w.leaf(&format!("b:{name}"), &[], text);
            }
        }
        if let Some(el) = was {
            write_unmodelled(&mut w, el);
        }
        w.close("b:Source");
    }
    w.close("b:Sources");
    w.into_bytes()
}

pub(super) fn bibliography_props_xml() -> Vec<u8> {
    let mut w = W::new();
    w.open(
        "ds:datastoreItem",
        &[("xmlns:ds", "http://schemas.openxmlformats.org/officeDocument/2006/customXml"), ("ds:itemID", "{3315B9A8-2323-4554-B8B2-1234567890AB}")],
    );
    w.open("ds:schemaRefs", &[]);
    w.empty("ds:schemaRef", &[("ds:uri", "http://schemas.openxmlformats.org/officeDocument/2006/bibliography")]);
    w.close("ds:schemaRefs");
    w.close("ds:datastoreItem");
    w.into_bytes()
}
