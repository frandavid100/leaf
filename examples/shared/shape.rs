//! What a document holds, to compare it before and after saving.
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use wordcraft_doc::{Block, Blocks, Document, InlineObject, PartKind, StoryRef};

#[derive(Default)]
pub struct Shape {
    pub text: Vec<String>,
    pub para: Vec<Value>,
    pub runs: Vec<Vec<(String, Value)>>,
    pub tables: Vec<Value>,
    pub objects: BTreeMap<String, usize>,
    /// Set for a note, which starts with its own mark: saving puts it back if it was deleted.
    pub note: bool,
}

/// Whose a tracked change is. Some documents ask for names to be taken out on saving.
fn author<'a>(doc: &Document, name: &'a str) -> &'a str {
    if doc.settings.remove_personal_info {
        "Author"
    } else {
        name
    }
}

/// Saving numbers the tracked changes again: what counts is whose they are.
fn name_changes(doc: &Document, value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (name, field) in fields {
                match field.as_u64().filter(|_| name == "rev") {
                    Some(n) => {
                        let change = doc.revisions.get(n as usize);
                        *field = json!(change.map(|c| author(doc, &c.author)));
                    }
                    // No span and a span of one are the same.
                    None if name == "span" && *field == 0 => *field = json!(1),
                    None => name_changes(doc, field),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| name_changes(doc, item)),
        _ => {}
    }
}

fn blank(blocks: &Blocks) -> bool {
    matches!(blocks.iter().map(|b| &**b).collect::<Vec<_>>()[..], [Block::Para(p)] if p.text.is_empty())
}

pub fn walk(doc: &Document, blocks: &Blocks, out: &mut Shape) {
    for block in blocks.iter() {
        match &**block {
            Block::Para(p) => {
                // The end of a bookmark takes no room, and is not kept without its start.
                let note = out.note;
                let skipped = |o: &InlineObject| match o {
                    InlineObject::BookmarkEnd { .. } => true,
                    InlineObject::NoteRef { .. } => note,
                    _ => false,
                };
                let ends: Vec<usize> = p
                    .objects_with_offsets()
                    .filter(|(_, o)| skipped(o))
                    .map(|(at, _)| at)
                    .collect();
                let clean = |from: usize, to: usize| -> String {
                    let text = p.text.get(from..to).unwrap_or("");
                    let letters = text.char_indices();
                    letters
                        .filter(|(i, _)| !ends.contains(&(from + i)))
                        .map(|(_, c)| c)
                        .collect()
                };
                out.text.push(clean(0, p.text.len()));
                out.para.push(json!(doc.styles.resolve_para(&p.props)));
                let mut offset = 0;
                let mut marks = p
                    .objects
                    .iter()
                    .filter(|o| !skipped(o))
                    .map(|o| json!(o)["type"].take());
                let mut runs: Vec<(String, Value)> = Vec::new();
                for r in p.runs.iter() {
                    let end = (offset + r.len).min(p.text.len());
                    let text = clean(offset, end);
                    offset = end;
                    if text.is_empty() {
                        continue;
                    }
                    let mut look =
                        json!(doc.styles.resolve_char(p.props.style.as_deref(), &r.props));
                    // Saving numbers the tracked changes again: what counts is whose they are.
                    for name in ["ins", "del"] {
                        if let Some(n) = look[name].as_u64() {
                            let change = doc.revisions.get(n as usize);
                            look[name] =
                                json!(change.map(|c| json!([c.kind, author(doc, &c.author)])));
                        }
                    }
                    if let Some(n) = look["fmt"].as_u64() {
                        look["fmt"] = json!(
                            doc.revisions
                                .get(n as usize)
                                .map(|c| author(doc, &c.author))
                        );
                    }
                    // The mark Word needs on right-to-left letters is only written on saving.
                    look["rtl"] = Value::Null;
                    for part in text.split_inclusive('\u{fffc}') {
                        let letters = part.trim_end_matches('\u{fffc}');
                        if !letters.is_empty() {
                            match runs.last_mut() {
                                Some(last) if last.1 == look => last.0.push_str(letters),
                                _ => runs.push((letters.into(), look.clone())),
                            }
                        }
                        if part.len() > letters.len() {
                            let mut look = look.clone();
                            let object = marks.next().unwrap_or_default();
                            match object.as_str() {
                                // The ends of a comment, bookmark or control have no look of their own.
                                Some(
                                    "bookmarkStart" | "commentStart" | "commentEnd"
                                    | "controlStart" | "controlEnd",
                                ) => {
                                    look = json!({});
                                }
                                // An equation only keeps its colour, see docs/LONG_SESSIONS.md.
                                Some("equation") => {
                                    look = json!({"ins": look["ins"], "del": look["del"]});
                                }
                                // Nor a note's number, but whose change it is.
                                Some("noteRef") => {
                                    look = json!({"ins": look["ins"], "del": look["del"]});
                                }
                                _ => {}
                            }
                            look["object"] = object;
                            runs.push(("\u{fffc}".into(), look));
                        }
                    }
                }
                out.runs.push(runs);
                let objects: Vec<_> = p.objects.iter().filter(|o| !skipped(o)).collect();
                for object in json!(objects).as_array().into_iter().flatten() {
                    let object = object
                        .as_array()
                        .and_then(|pair| pair.last())
                        .unwrap_or(object);
                    let name = object
                        .get("kind")
                        .or(object.get("type"))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .or_else(|| object.as_object()?.keys().next().cloned())
                        .unwrap_or_else(|| object.to_string().chars().take(30).collect());
                    *out.objects.entry(name).or_default() += 1;
                }
            }
            Block::Table(t) => {
                let mut look = json!({"grid": t.grid, "props": t.props,
                    "rows": t.rows.iter().map(|r| json!([r.props,
                        r.cells.iter().map(|c| json!(c.props)).collect::<Vec<_>>()])).collect::<Vec<_>>()});
                name_changes(doc, &mut look);
                out.tables.push(look);
                for row in &t.rows {
                    for cell in &row.cells {
                        walk(doc, &cell.blocks, out);
                    }
                }
            }
        }
    }
}

pub fn shape(doc: &Document) -> (Shape, Shape) {
    let (mut body, mut parts) = (Shape::default(), Shape::default());
    walk(doc, &doc.body, &mut body);
    // Only what the text leads to is saved: not a header that no section uses, nor the text of a
    // box or a note that was deleted. Notes go in the order of their marks.
    let mut notes: Vec<u32> = Vec::new();
    let mut stories = vec![StoryRef::Body];
    for (_, section) in doc.sections() {
        for set in [&section.headers, &section.footers] {
            let parts = [set.default, set.first, set.even];
            stories.extend(parts.into_iter().flatten().map(StoryRef::Part));
        }
    }
    let mut used = std::collections::BTreeSet::new();
    let mut n = 0;
    while let Some(&story) = stories.get(n) {
        n += 1;
        if !used.insert(story) {
            continue;
        }
        for path in doc.para_paths(story) {
            for object in doc.para(story, &path).iter().flat_map(|p| &p.objects) {
                stories.extend(object.text_boxes().into_iter().map(StoryRef::Part));
                if let InlineObject::NoteRef { id, .. } = object
                    && !notes.contains(id)
                {
                    notes.push(*id);
                    stories.push(StoryRef::Part(*id));
                }
            }
        }
    }
    let is_note =
        |part: &wordcraft_doc::Part| matches!(part.kind, PartKind::Footnote | PartKind::Endnote);
    // Saving may number the others again: put them in an order that only their content decides.
    let others: Vec<_> = doc
        .parts
        .iter()
        .filter(|(id, part)| match part.kind {
            // A header left empty is not saved either.
            PartKind::Header | PartKind::Footer => {
                used.contains(&StoryRef::Part(**id)) && !blank(&part.blocks)
            }
            PartKind::TextBox => used.contains(&StoryRef::Part(**id)),
            _ => !is_note(part),
        })
        .map(|(_, part)| part)
        .collect();
    let mut others: Vec<_> = others
        .into_iter()
        .map(|part| {
            let mut one = Shape::default();
            walk(doc, &part.blocks, &mut one);
            // Deleting a box with the changes tracked marks its text too, as Word does, on saving.
            let mut runs: Vec<_> = one.runs.iter_mut().flatten().collect();
            if part.kind == PartKind::TextBox && runs.iter().all(|run| !run.1["del"].is_null()) {
                runs.iter_mut().for_each(|run| run.1["del"] = Value::Null);
            }
            (part, one)
        })
        .collect();
    others.sort_by_cached_key(|(part, one)| {
        json!([part.kind, one.text, one.para, one.runs, one.tables]).to_string()
    });
    let trace = std::env::var_os("LEAF_TRACE").is_some();
    for (part, one) in others {
        if trace {
            eprintln!("  part {:?} {} {:?}", part.kind, one.tables.len(), one.text);
        }
        parts.text.extend(one.text);
        parts.para.extend(one.para);
        parts.runs.extend(one.runs);
        parts.tables.extend(one.tables);
        for (name, n) in one.objects {
            *parts.objects.entry(name).or_default() += n;
        }
    }
    parts.note = true;
    for part in notes.iter().filter_map(|id| doc.parts.get(id)) {
        walk(doc, &part.blocks, &mut parts);
    }
    (body, parts)
}

/// Where two JSON values differ, by property name.
pub fn keys(a: &Value, b: &Value, path: &str, out: &mut BTreeMap<String, usize>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for key in x
                .keys()
                .chain(y.keys())
                .collect::<std::collections::BTreeSet<_>>()
            {
                let null = Value::Null;
                keys(
                    x.get(key).unwrap_or(&null),
                    y.get(key).unwrap_or(&null),
                    &format!("{path}.{key}"),
                    out,
                );
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, j) in x.iter().zip(y) {
                keys(i, j, path, out);
            }
        }
        (Value::Number(x), Value::Number(y))
            if (x.as_f64().unwrap_or(0.) - y.as_f64().unwrap_or(0.)).abs() < 0.06 => {}
        _ if a == b => {}
        _ => *out.entry(path.into()).or_default() += 1,
    }
}

/// Tell what changed in a run, for looking into one document.
fn trace(text: &str, a: &Value, b: &Value) {
    let (Some(a), Some(b)) = (a.as_object(), b.as_object()) else {
        return;
    };
    for name in a.keys().chain(b.keys().filter(|k| !a.contains_key(*k))) {
        if a.get(name) != b.get(name) {
            eprintln!(
                "  {text:?} {} {name}: {:?} to {:?}",
                b.get("object").unwrap_or(&Value::Null),
                a.get(name),
                b.get(name)
            );
        }
    }
}

pub fn compare(a: &Shape, b: &Shape) -> Value {
    let mut out = Map::new();
    if a.text != b.text {
        let first = a
            .text
            .iter()
            .zip(&b.text)
            .position(|(x, y)| x != y)
            .unwrap_or(a.text.len().min(b.text.len()));
        let cut = |s: &Shape| {
            s.text
                .get(first)
                .map(|t| t.chars().take(80).collect::<String>())
        };
        out.insert(
            "text".into(),
            json!({"paras": [a.text.len(), b.text.len()], "first": first, "was": cut(a), "is": cut(b),
                "chars": [a.text.iter().map(|t| t.chars().count()).sum::<usize>(), b.text.iter().map(|t| t.chars().count()).sum::<usize>()]}),
        );
    }
    let mut diff = BTreeMap::new();
    if a.text.len() == b.text.len() {
        for (x, y) in a.para.iter().zip(&b.para) {
            keys(x, y, "p", &mut diff);
        }
        for (x, y) in a.runs.iter().zip(&b.runs) {
            if x == y {
                continue;
            }
            // The same letters can be split into other runs: compare them by their letters.
            let (mut x, mut y) = (x.iter(), y.iter());
            let (mut i, mut j) = (x.next(), y.next());
            let (mut from_x, mut from_y) = (0, 0);
            while let (Some(p), Some(q)) = (i, j) {
                let n = (p.0.len() - from_x).min(q.0.len() - from_y);
                if p.1 != q.1 && std::env::var_os("LEAF_TRACE").is_some() {
                    trace(&p.0[from_x..from_x + n], &p.1, &q.1);
                }
                keys(&p.1, &q.1, "r", &mut diff);
                (from_x, from_y) = (from_x + n, from_y + n);
                if from_x == p.0.len() {
                    (i, from_x) = (x.next(), 0);
                }
                if from_y == q.0.len() {
                    (j, from_y) = (y.next(), 0);
                }
            }
        }
    }
    if a.tables.len() != b.tables.len() {
        diff.insert("t#count".into(), a.tables.len().abs_diff(b.tables.len()));
    } else {
        for (x, y) in a.tables.iter().zip(&b.tables) {
            if x != y && std::env::var_os("LEAF_TRACE").is_some() {
                eprintln!("  table {x}\n  now   {y}");
            }
            keys(x, y, "t", &mut diff);
        }
    }
    if !diff.is_empty() {
        out.insert("format".into(), json!(diff));
    }
    if a.objects != b.objects {
        out.insert("objects".into(), json!([a.objects, b.objects]));
    }
    Value::Object(out)
}

pub fn both(a: &(Shape, Shape), b: &(Shape, Shape)) -> Value {
    json!({"body": compare(&a.0, &b.0), "parts": compare(&a.1, &b.1)})
}
