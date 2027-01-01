//! The titles of pictures and tables: what each kind is called in the document, and the lists
//! that gather them (Word's tables of figures).
use serde_json::json;
use wordcraft_doc::{Pos, StoryRef, para::InlineObject};
use wordcraft_engine::Session;
use wordcraft_engine::cmd::{
    citations::{caption_label, caption_labels, is_caption, ref_targets},
    references::FieldCode,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Figures,
    Tables,
    /// Titles with a label of the document's own, such as "Map" or "Equation".
    Other,
}

/// A label that numbers titles in the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    /// The identifier of its numbers, as the fields name it.
    pub ident: String,
    /// The label as it reads before the number.
    pub shown: String,
    pub kind: Kind,
}

/// What figures and tables are called in the languages Word is used in the most.
const FIGURES: [&str; 14] = [
    "figure",
    "figura",
    "ilustración",
    "illustration",
    "il·lustració",
    "imagen",
    "image",
    "imatge",
    "imaxe",
    "imagem",
    "immagine",
    "abbildung",
    "fig.",
    "ilustração",
];
const TABLES: [&str; 8] = [
    "table", "tabla", "taula", "táboa", "tabela", "tableau", "tabella", "tabelle",
];

fn kind(ident: &str, shown: &str) -> Kind {
    let is = |names: &[&str]| {
        [ident, shown]
            .iter()
            .any(|name| names.contains(&name.to_lowercase().as_str()))
    };
    if is(&FIGURES) {
        Kind::Figures
    } else if is(&TABLES) {
        Kind::Tables
    } else {
        Kind::Other
    }
}

/// The labels of the document's titles, the first ones first.
pub fn labels(s: &Session) -> Vec<Label> {
    let mut labels: Vec<Label> = Vec::new();
    for path in s.doc.para_paths(StoryRef::Body) {
        let Some(p) = s.doc.para(StoryRef::Body, &path) else {
            continue;
        };
        let Some(ident) = p.objects.iter().find_map(sequence) else {
            continue;
        };
        if !is_caption(&s.doc, p) || labels.iter().any(|l| l.ident.eq_ignore_ascii_case(&ident)) {
            continue;
        }
        let shown = caption_label(p, &p.plain_text()).unwrap_or_else(|| ident.replace('_', " "));
        labels.push(Label {
            kind: kind(&ident, &shown),
            ident,
            shown,
        });
    }
    labels
}

fn sequence(object: &InlineObject) -> Option<String> {
    let InlineObject::Field { instr, .. } = object else {
        return None;
    };
    let code = FieldCode::parse(instr);
    (code.name == "SEQ").then(|| code.args.first().cloned())?
}

/// What a new title of a picture or a table is called: as the others of the document, or else
/// as Word calls it in the document's language.
pub fn label_for(s: &Session, kind: Kind) -> String {
    if let Some(label) = labels(s).into_iter().rfind(|label| label.kind == kind) {
        return label.shown;
    }
    let language = crate::proofing_defaults::language(s).to_lowercase();
    let (figure, table) = match language.split(['-', '_']).next().unwrap_or_default() {
        "es" => ("Ilustración", "Tabla"),
        "ca" => ("Il·lustració", "Taula"),
        "gl" => ("Ilustración", "Táboa"),
        "pt" => ("Figura", "Tabela"),
        "fr" => ("Figure", "Tableau"),
        "it" => ("Figura", "Tabella"),
        "de" => ("Abbildung", "Tabelle"),
        _ => ("Figure", "Table"),
    };
    (if kind == Kind::Tables { table } else { figure }).into()
}

/// What a cross-reference of kind `to` can point at, as `ref_targets` gives it. Figures and
/// tables are those of any label of theirs, whatever language it is in.
pub fn reference_targets(s: &Session, to: &str) -> Vec<(String, Pos)> {
    let Some(kind) = titles(to) else {
        return ref_targets(s, to);
    };
    let mut targets = Vec::new();
    for label in shown(s, kind) {
        targets.extend(ref_targets(s, &format!("label:{label}")));
    }
    targets
}

/// The kind that the engine knows the target `text` by.
pub fn reference_kind(s: &Session, to: &str, text: &str) -> String {
    let labels = titles(to).map(|kind| shown(s, kind)).unwrap_or_default();
    labels
        .into_iter()
        .map(|label| format!("label:{label}"))
        .find(|to| ref_targets(s, to).iter().any(|(target, _)| target == text))
        .unwrap_or_else(|| to.into())
}

fn titles(to: &str) -> Option<Kind> {
    match to {
        "figure" => Some(Kind::Figures),
        "table" => Some(Kind::Tables),
        _ => None,
    }
}

fn shown(s: &Session, kind: Kind) -> Vec<String> {
    let mut labels = caption_labels(s);
    labels.retain(|label| self::kind(label, label) == kind);
    labels
}

/// What a list shows of each title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub label: bool,
    pub pages: bool,
    pub right: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            label: true,
            pages: true,
            right: true,
        }
    }
}

/// Insert a list of the titles that `label` numbers at the caret, under `title`.
pub fn insert(s: &mut Session, label: &str, title: &str) -> Result<(), String> {
    if s.sel.focus.story != StoryRef::Body || s.sel.focus.path.depth() > 0 {
        return Err(crate::t!("Place the cursor in the main text, outside tables.").into());
    }
    s.run(
        "references.tableOfFigures",
        &json!({"label": label, "hyperlinks": true, "title": title}),
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// The list at `pos`: where its field starts and what it shows.
pub fn at(s: &Session, pos: &Pos) -> Option<(Pos, Options)> {
    if pos.story != StoryRef::Body {
        return None;
    }
    let range = s.doc.field_ranges(StoryRef::Body).into_iter().find(|r| {
        !r.locked
            && r.start.path <= pos.path
            && pos.path <= r.end.path
            && FieldCode::parse(&r.instr).is_table_of_figures()
    })?;
    let code = FieldCode::parse(&range.instr);
    Some((
        range.start,
        Options {
            label: !code.has('a'),
            pages: !code.has('n'),
            right: !code.has('p'),
        },
    ))
}

/// Show `options` in the list whose field starts at `start`.
pub fn change(s: &mut Session, start: &Pos, options: &Options) -> Result<(), String> {
    crate::operations::atomic(s, crate::t!("Change List"), |s| {
        let gone = || String::from(crate::t!("The list could not be found."));
        let p = s
            .doc
            .para_mut(start.story, &start.path)
            .map_err(|e| e.to_string())?;
        let Some(InlineObject::FieldStart { instr, .. }) = p.object_at_mut(start.off) else {
            return Err(gone());
        };
        *instr = code(instr, options);
        p.touch();
        s.touch();
        rebuild(s)
    })
}

/// The instruction `instr` with what `options` says, and everything else it had.
fn code(instr: &str, options: &Options) -> String {
    let mut f = FieldCode::parse(instr);
    let ident = f
        .arg('c')
        .or_else(|| f.arg('a'))
        .unwrap_or("Figure")
        .to_string();
    let had = |f: &FieldCode, key| f.switches.iter().find(|(k, _)| *k == key).cloned();
    let (pages, right) = (had(&f, 'n'), had(&f, 'p'));
    f.switches
        .retain(|(k, _)| !matches!(k, 'a' | 'c' | 'n' | 'p'));
    f.switches
        .push((if options.label { 'c' } else { 'a' }, Some(ident)));
    if !options.pages {
        f.switches.push(pages.unwrap_or(('n', None)));
    }
    if !options.right {
        f.switches.push(right.unwrap_or(('p', Some(" ".into()))));
    }
    let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    let mut text = f.name;
    for arg in &f.args {
        text.push_str(&format!(" {}", quote(arg)));
    }
    for (key, arg) in &f.switches {
        text.push_str(&format!(" \\{key}"));
        if let Some(arg) = arg {
            text.push_str(&format!(" {}", quote(arg)));
        }
    }
    text
}

fn rebuild(s: &mut Session) -> Result<(), String> {
    crate::references::keeping_citations(s, |s| {
        s.join_next_undo();
        s.run("references.updateFigures", &json!({}))
            .map(|_| ())
            .map_err(|e| e.to_string())
    })
}
