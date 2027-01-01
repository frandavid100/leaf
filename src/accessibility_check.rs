//! What makes a document hard to read for some people, and the changes that solve it.
//!
//! The engine finds the problems; here they are grouped by kind, worst first, without those
//! that Word does not count either.
use serde_json::{Value, json};
use wordcraft_doc::{
    Pos, StoryRef,
    para::{InlineObject, OBJ},
};
use wordcraft_engine::Session;

/// The kinds of problem, in the order they are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rule {
    Description,
    HeaderRow,
    Contrast,
    LooksLikeHeading,
    HeadingOrder,
    LinkText,
    Title,
    EmptyCells,
    MergedCells,
    Floating,
    EmptyParagraphs,
}

impl Rule {
    fn from_engine(name: &str) -> Option<Self> {
        Some(match name {
            "altText" => Self::Description,
            "tableHeader" => Self::HeaderRow,
            "contrast" => Self::Contrast,
            "visualHeading" => Self::LooksLikeHeading,
            "headingOrder" => Self::HeadingOrder,
            "docTitle" => Self::Title,
            "blankRow" | "blankColumn" => Self::EmptyCells,
            "mergedCells" => Self::MergedCells,
            "floating" => Self::Floating,
            "blankParagraphs" => Self::EmptyParagraphs,
            _ => return None,
        })
    }
    /// A name for widgets and tests.
    pub fn id(self) -> &'static str {
        match self {
            Self::Description => "description",
            Self::HeaderRow => "header-row",
            Self::Contrast => "contrast",
            Self::LooksLikeHeading => "looks-like-heading",
            Self::HeadingOrder => "heading-order",
            Self::LinkText => "link-text",
            Self::Title => "title",
            Self::EmptyCells => "empty-cells",
            Self::MergedCells => "merged-cells",
            Self::Floating => "floating",
            Self::EmptyParagraphs => "empty-paragraphs",
        }
    }
    /// Where the whole paragraph is what has to change.
    fn is_text(self) -> bool {
        matches!(
            self,
            Self::Contrast | Self::LooksLikeHeading | Self::HeadingOrder
        )
    }
}

/// One of the places that have the problem. The whole document has none to go to.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub range: Option<(Pos, Pos)>,
    /// The beginning of its text, or empty.
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub rule: Rule,
    pub places: Vec<Place>,
}

/// More than this is a wall of rows; they come as the first ones are solved.
pub const MOST_PLACES: usize = 50;

fn beginning(text: &str) -> String {
    let line: Vec<_> = text
        .split(|c: char| c.is_whitespace() || c == OBJ)
        .filter(|word| !word.is_empty())
        .collect();
    let line = line.join(" ");
    match line.char_indices().nth(60) {
        Some((end, _)) => format!("{}…", line[..end].trim_end()),
        None => line,
    }
}

/// The problems of the document as it is now.
pub fn check(s: &mut Session) -> Vec<Problem> {
    let found: Vec<_> = s
        .accessibility_findings()
        .iter()
        .filter_map(|finding| {
            let rule = Rule::from_engine(finding["rule"].as_str()?)?;
            Some((
                rule,
                finding.get("pos").cloned(),
                finding.get("select").cloned(),
            ))
        })
        .collect();
    let empty = s.doc.plain_text(StoryRef::Body).trim().is_empty();
    let mut problems: Vec<Problem> = Vec::new();
    let mut add = |rule: Rule, place: Place| match problems.iter_mut().find(|p| p.rule == rule) {
        Some(problem) => {
            // A table with several empty rows is one place to go to.
            if problem.places.last() != Some(&place) {
                problem.places.push(place);
            }
        }
        None => problems.push(Problem {
            rule,
            places: vec![place],
        }),
    };
    for (rule, at, selection) in found {
        if rule == Rule::Title {
            if !empty {
                let text = String::new();
                add(rule, Place { range: None, text });
            }
            continue;
        }
        let Some(place) = place(s, rule, at, selection) else {
            continue;
        };
        add(rule, place);
    }
    for place in vague_links(s) {
        add(Rule::LinkText, place);
    }
    problems.sort_by_key(|problem| problem.rule);
    problems
}

fn place(s: &Session, rule: Rule, at: Option<Value>, selection: Option<Value>) -> Option<Place> {
    let read = |value: &Value| serde_json::from_value::<Pos>(value.clone()).ok();
    if let Some(selection) = selection {
        let range = (read(&selection["anchor"])?, read(&selection["focus"])?);
        let text = s
            .doc
            .para_at(&range.0)?
            .object_at(range.0.off)
            .map(|object| match object {
                InlineObject::Image { .. } => crate::t!("Image"),
                InlineObject::Graphic { .. } => crate::t!("Chart"),
                InlineObject::Shape { story: Some(_), .. } => crate::t!("Text Box"),
                InlineObject::Shape { .. } => crate::t!("Shape"),
                _ => crate::t!("Object"),
            })?;
        return Some(Place {
            range: Some(range),
            text: text.into(),
        });
    }
    let start = read(&at?)?;
    let paragraph = s.doc.para_at(&start)?;
    let text = beginning(&paragraph.plain_text());
    let mut end = start.clone();
    if rule.is_text() {
        end.off = paragraph.text.len();
    }
    Some(Place {
        range: Some((start, end)),
        text,
    })
}

/// Texts that say nothing about where the link goes when it is read on its own.
const VAGUE: [&str; 14] = [
    "click here",
    "here",
    "this link",
    "link",
    "more",
    "read more",
    "haz clic aquí",
    "haga clic aquí",
    "pincha aquí",
    "pulsa aquí",
    "aquí",
    "enlace",
    "más información",
    "leer más",
];

fn vague_links(s: &Session) -> Vec<Place> {
    let mut places = Vec::new();
    for path in s.doc.para_paths(StoryRef::Body) {
        let Some(paragraph) = s.doc.para(StoryRef::Body, &path) else {
            continue;
        };
        let mut end = 0;
        for runs in paragraph.runs.chunk_by(|a, b| a.props.link == b.props.link) {
            let start = end;
            end += runs.iter().map(|run| run.len).sum::<usize>();
            let Some(text) = paragraph.text.get(start..end) else {
                break;
            };
            let said = text.trim().trim_matches(|c: char| !c.is_alphanumeric());
            if runs[0].props.link.is_some() && VAGUE.contains(&said.to_lowercase().as_str()) {
                let at = |off| Pos::new(StoryRef::Body, path.clone(), off);
                places.push(Place {
                    range: Some((at(start), at(end))),
                    text: beginning(text),
                });
            }
        }
    }
    places
}

/// Show the place in the document.
pub fn go(s: &mut Session, place: &Place) -> Result<(), String> {
    let Some((start, end)) = &place.range else {
        return Ok(());
    };
    if start == end {
        return crate::selection::set_caret(s, start, false);
    }
    crate::selection::select_range(s, start, end)
}

/// A change that solves the problem in one place.
#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    Describe(String),
    Decorative,
    UseHeaderRow,
    InLine,
    Name(String),
}

pub fn fix(s: &mut Session, place: &Place, fix: &Fix) -> Result<(), String> {
    let (command, options) = match fix {
        Fix::Describe(text) => ("object.altText", json!({"text": text.trim()})),
        Fix::Decorative => ("object.altText", json!({"decorative": true})),
        Fix::UseHeaderRow => ("table.repeatHeader", json!({"value": true})),
        Fix::InLine => ("arrange.wrap", json!({"wrap": "inline"})),
        Fix::Name(title) => ("file.properties", json!({"title": title.trim()})),
    };
    crate::operations::atomic(s, crate::t!("Accessibility"), |s| {
        go(s, place)?;
        s.run(command, &options)
            .map(|_| ())
            .map_err(|e| e.to_string())
    })
}
