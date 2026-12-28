//! Fields of a form (content controls and the fields of older Word forms), and what a restricted
//! document lets its reader change. WordCraft owns both; this only finds, fills in and explains.
use serde_json::{Value, json};
use wordcraft_doc::{
    Document, Pos, StoryRef, control::ControlKind, legacy_form::LegacyForm, para::InlineObject,
};
use wordcraft_engine::{Session, cmd::form_fields, cmd::protect};

use crate as wordcraft_gnome;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    CheckBox {
        checked: bool,
    },
    List {
        items: Vec<String>,
        chosen: Option<usize>,
    },
    /// Year, month and day, when one is chosen.
    Date {
        value: Option<(i32, u32, u32)>,
    },
    /// A text field of an older form: its text isn't part of the page's text.
    Entry {
        value: String,
        max: Option<usize>,
    },
    /// Text written on the page itself.
    Text,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// Its content on the page.
    pub from: Pos,
    pub to: Pos,
    pub name: String,
    pub kind: Kind,
    older: bool,
    typing: bool,
}

impl Field {
    /// Something to press or choose, rather than text to type in the page.
    pub fn activates(&self) -> bool {
        self.kind != Kind::Text
    }

    /// Its text can also be typed in the page.
    pub fn takes_typing(&self) -> bool {
        self.typing
    }

    /// Its content is part of the page's text.
    pub fn on_page(&self) -> bool {
        !self.older
    }
}

/// The fields that can be filled in, in the order of the document.
pub fn fields(doc: &Document) -> Vec<Field> {
    let mut found = Vec::new();
    let closed = matches!(
        doc.settings.protection.as_deref(),
        Some("readOnly" | "comments")
    );
    if closed && doc.perm_ranges().is_empty() {
        return found;
    }
    for story in doc.control_stories() {
        for range in doc.control_ranges(story) {
            if !range.control.lock.can_edit() {
                continue;
            }
            let (from, control) = (range.content_start(), &range.control);
            let kind = match &control.kind {
                ControlKind::CheckBox { checked, .. } => Kind::CheckBox { checked: *checked },
                ControlKind::ComboBox { items, .. } | ControlKind::DropDown { items, .. } => {
                    let shown = doc.control_text(&range);
                    Kind::List {
                        chosen: (!control.showing_placeholder)
                            .then(|| items.iter().position(|item| item.display == shown))
                            .flatten(),
                        items: items.iter().map(|item| item.display.clone()).collect(),
                    }
                }
                ControlKind::Date { full_date, .. } => Kind::Date {
                    value: wordcraft_engine::cmd::controls::parse_date(full_date)
                        .filter(|_| !control.showing_placeholder)
                        .and_then(|(y, m, d)| Some((i32::try_from(y).ok()?, m, d))),
                },
                ControlKind::Text { .. } | ControlKind::RichText => Kind::Text,
                _ => continue,
            };
            let name = if control.title.is_empty() {
                &control.tag
            } else {
                &control.title
            };
            found.push(Field {
                from,
                to: range.end.clone(),
                name: name.clone(),
                kind,
                older: false,
                typing: control.kind.takes_typing(),
            });
        }
    }
    for (from, to) in form_fields::fillable_spans(doc) {
        let object = doc.para_at(&from).and_then(|p| p.object_at(from.off));
        let Some(object @ InlineObject::Field { result, .. }) = object else {
            continue;
        };
        let Some(form) = object.legacy_form() else {
            continue;
        };
        let name = form.name().to_owned();
        let kind = match form {
            LegacyForm::CheckBox { checked, .. } => Kind::CheckBox { checked },
            LegacyForm::DropDown {
                entries, selected, ..
            } => Kind::List {
                chosen: (selected < entries.len()).then_some(selected),
                items: entries,
            },
            LegacyForm::Text { max_len, .. } => Kind::Entry {
                value: if result.trim().is_empty() {
                    String::new()
                } else {
                    result.clone()
                },
                max: max_len.and_then(|n| usize::try_from(n).ok()),
            },
        };
        found.push(Field {
            from,
            to,
            name,
            kind,
            older: true,
            typing: false,
        });
    }
    // A control that only surrounds other fields isn't one to fill in itself.
    let inner: Vec<_> = found
        .iter()
        .map(|f| (f.from.clone(), f.to.clone()))
        .collect();
    found.retain(|f| {
        f.kind != Kind::Text
            || !inner.iter().any(|(from, to)| {
                from.story == f.from.story
                    && (from, to) != (&f.from, &f.to)
                    && f.from <= *from
                    && *to <= f.to
            })
    });
    found.sort_by(|a, b| a.from.cmp(&b.from));
    found
}

/// The field at a place of the document.
pub fn at<'a>(fields: &'a [Field], pos: &'a Pos) -> Option<&'a Field> {
    touching(fields, pos).next()
}

/// The fields a place is in or beside: two may share an edge.
pub fn touching<'a>(fields: &'a [Field], pos: &'a Pos) -> impl Iterator<Item = &'a Field> {
    fields
        .iter()
        .filter(move |f| f.from.story == pos.story && f.from <= *pos && *pos <= f.to)
}

/// The next field after a place, or the one before it, going round the same text.
pub fn next<'a>(fields: &'a [Field], pos: &Pos, back: bool) -> Option<&'a Field> {
    let mut here = fields.iter().filter(|f| f.from.story == pos.story);
    if back {
        let last = here.clone().next_back();
        here.rev().find(|f| f.to < *pos).or(last)
    } else {
        let first = here.clone().next();
        here.find(|f| f.from > *pos).or(first)
    }
}

fn run(session: &mut Session, field: &Field, id: &str, mut args: Value) -> Result<(), String> {
    args["at"] = serde_json::to_value(&field.from).map_err(|e| e.to_string())?;
    session
        .run(id, &args)
        .map(|_| ())
        .map_err(|e| refusal(&session.doc).map_or_else(|| e.to_string(), str::to_owned))
}

pub fn toggle(session: &mut Session, field: &Field) -> Result<(), String> {
    let id = if field.older {
        "developer.fillFormField"
    } else {
        "developer.toggleCheckBox"
    };
    run(session, field, id, json!({}))
}

pub fn choose(session: &mut Session, field: &Field, index: usize) -> Result<(), String> {
    let id = if field.older {
        "developer.fillFormField"
    } else {
        "developer.chooseItem"
    };
    run(session, field, id, json!({ "index": index }))
}

pub fn set_date(
    session: &mut Session,
    field: &Field,
    (year, month, day): (i32, u32, u32),
) -> Result<(), String> {
    let date = format!("{year:04}-{month:02}-{day:02}");
    run(session, field, "developer.setDate", json!({ "date": date }))
}

pub fn write(session: &mut Session, field: &Field, text: &str) -> Result<(), String> {
    run(
        session,
        field,
        "developer.fillFormField",
        json!({ "text": text }),
    )
}

/// What the author of a document lets others change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restriction {
    ReadOnly,
    /// Read only, but for some parts.
    Parts,
    Form,
    Comments,
    Tracked,
    Styles,
}

pub fn restriction(session: &Session) -> Option<Restriction> {
    let count = |key: &str| protect::state(session)[key].as_u64().unwrap_or(0);
    let mode = session.doc.settings.protection.as_deref()?;
    Some(match mode {
        "forms" if protect::has_open_section(&session.doc) => Restriction::Parts,
        "forms" if count("formFields") > 0 => Restriction::Form,
        "comments" => Restriction::Comments,
        "trackedChanges" => Restriction::Tracked,
        "none" => Restriction::Styles,
        "readOnly" if count("exceptions") > 0 => Restriction::Parts,
        _ => Restriction::ReadOnly,
    })
}

impl Restriction {
    pub fn text(self) -> &'static str {
        match self {
            Self::ReadOnly => wordcraft_gnome::t!("This document is read-only."),
            Self::Parts => wordcraft_gnome::t!("Only some parts of this document can be changed."),
            Self::Form => wordcraft_gnome::t!("Only the fields of this form can be filled in."),
            Self::Comments => {
                wordcraft_gnome::t!("Only comments can be added to this document.")
            }
            Self::Tracked => wordcraft_gnome::t!("All changes to this document are tracked."),
            Self::Styles => {
                wordcraft_gnome::t!("The formatting of this document is limited to its styles.")
            }
        }
    }
}

/// The text of the document can't be changed freely.
pub fn locked(doc: &Document) -> bool {
    matches!(
        doc.settings.protection.as_deref(),
        Some("readOnly" | "comments" | "forms")
    )
}

/// Why a change to a locked document was refused.
pub fn refusal(doc: &Document) -> Option<&'static str> {
    Some(match doc.settings.protection.as_deref()? {
        "forms" => wordcraft_gnome::t!("Only the fields of this form can be filled in."),
        "comments" => Restriction::Comments.text(),
        "readOnly" => wordcraft_gnome::t!("This part of the document can't be changed."),
        _ => return None,
    })
}

pub fn needs_password(doc: &Document) -> bool {
    !doc.settings.protect_hash.is_empty()
}

/// Lift the restriction, as Word's Stop Protection does.
pub fn allow_editing(session: &mut Session, password: &str) -> Result<(), String> {
    session
        .run(
            "review.restrict",
            &json!({ "stop": true, "password": password }),
        )
        .map(|_| ())
        .map_err(|e| {
            if e.to_string().contains(protect::UNSUPPORTED_PASSWORD) {
                wordcraft_gnome::t!("Leaf can't check this kind of password.").to_owned()
            } else {
                wordcraft_gnome::t!("That is not the password of this document. Try again.")
                    .to_owned()
            }
        })
}

/// Where the caret goes to fill in a field: its text selected, ready to be replaced.
pub fn select(session: &mut Session, field: &Field) -> Result<(), String> {
    if matches!(field.kind, Kind::CheckBox { .. }) && !field.older {
        return wordcraft_gnome::selection::set_caret(session, &field.from, false);
    }
    wordcraft_gnome::selection::select_range(session, &field.from, &field.to)
}

/// Does Tab go through the fields, instead of writing a tab?
pub fn tab_moves(session: &Session) -> bool {
    let caret = &session.sel.focus;
    session.doc.settings.protection.as_deref() == Some("forms")
        && caret.story == StoryRef::Body
        && !protect::in_open_section(&session.doc, caret)
}

/// Tools that change the document have to stay off at the caret.
pub fn tools_locked(session: &Session) -> bool {
    !matches!(restriction(session), None | Some(Restriction::Tracked))
        && !protect::in_open_section(&session.doc, &session.sel.focus)
}
