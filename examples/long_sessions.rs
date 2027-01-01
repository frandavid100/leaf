//! Optional audit worker: long editing sessions made up at random; not a test or release gate.
//! `long_sessions INPUT OUT_DIR SEED ROUNDS EDITS [docx|odt] [PICTURE]` prints one JSON line.
//! Each round edits as the interface does, undoes and redoes it all, saves and opens the file
//! again. The same arguments always give the same session.
//! `until-killed INPUT DIR SEED PICTURE` and `after-kill DIR` try the recovery copy.
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, path::Path};
use wordcraft_doc::{Document, Pos, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    annotations, cleaning, drawings, editing, equations, formatting, header_footer, history, links,
    list_levels, operations, pictures, references, review, saving, search, selection, styles,
    table_data, tables,
};

#[path = "shared/shape.rs"]
mod shape;

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 {
        // SplitMix64.
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    fn pick<'a, T: ?Sized>(&mut self, from: &[&'a T]) -> &'a T {
        from[self.below(from.len())]
    }
}

type Outcome = Result<(), String>;

fn run(s: &mut Session, id: &str, args: Value) -> Outcome {
    s.run(id, &args).map(|_| ()).map_err(|e| e.to_string())
}
fn edit(s: &mut Session, edit: editing::Edit) -> Outcome {
    editing::apply(s, edit).map(|_| ())
}

/// A place in the text, now and then in a header, a note or a text box.
fn place(s: &Session, d: &mut Dice, tables_only: bool) -> Option<Pos> {
    let parts: Vec<u32> = s.doc.parts.keys().copied().collect();
    let story = if !tables_only && !parts.is_empty() && d.chance(12) {
        StoryRef::Part(parts[d.below(parts.len())])
    } else {
        StoryRef::Body
    };
    let mut paths = s.doc.para_paths(story);
    if tables_only {
        paths.retain(|p| p.cell().is_some());
    }
    let path = paths.get(d.below(paths.len()))?.clone();
    let text = &s.doc.para(story, &path)?.text;
    let spots: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| i)
        .chain([text.len()])
        .collect();
    let off = match d.below(4) {
        0 => 0,
        1 => text.len(),
        _ => spots[d.below(spots.len())],
    };
    Some(Pos { story, path, off })
}
fn go(s: &mut Session, d: &mut Dice) -> Outcome {
    match place(s, d, false) {
        Some(pos) => selection::set_caret(s, &pos, false),
        None => Ok(()),
    }
}
/// Select a word, or up to a few lines.
fn choose(s: &mut Session, d: &mut Dice) -> Outcome {
    for _ in 0..6 {
        go(s, d)?;
        let pos = s.sel.focus.clone();
        if d.chance(20) {
            for _ in 0..1 + d.below(3) {
                selection::move_caret(s, "down", true)?;
            }
        } else if let Some(range) = selection::word_range(s, &pos) {
            selection::select_range(s, &range.0, &range.1)?;
        }
        if !s.sel.is_collapsed() {
            break;
        }
    }
    Ok(())
}
fn into_table(s: &mut Session, d: &mut Dice) -> Outcome {
    let pos = place(s, d, true).ok_or("no table")?;
    selection::set_caret(s, &pos, false)
}
/// The place of a picture or shape chosen by `wanted`.
fn object(
    s: &Session,
    d: &mut Dice,
    wanted: impl Fn(&wordcraft_doc::InlineObject) -> bool,
) -> Result<Pos, String> {
    let mut found = Vec::new();
    for path in s.doc.para_paths(StoryRef::Body) {
        let Some(p) = s.doc.para(StoryRef::Body, &path) else {
            continue;
        };
        for (off, o) in p.objects_with_offsets() {
            if wanted(o) {
                let story = StoryRef::Body;
                let path = path.clone();
                found.push(Pos { story, path, off });
            }
        }
    }
    if found.is_empty() {
        return Err("no object".into());
    }
    Ok(found.swap_remove(d.below(found.len())))
}

const WORDS: [&str; 14] = [
    "casa",
    " y ",
    "Hello. world ",
    "ñandú «ok» ",
    "\"",
    "'s ",
    "1/2 ",
    "(c) ",
    "👩‍👩‍👧 ",
    "e\u{301}",
    "-- ",
    "العربية ",
    "teh ",
    "https://example.org ",
];

type Act = fn(&mut Session, &mut Dice, &Path) -> Outcome;
/// What a session is made of, and how often each thing is done.
const ACTS: &[(&str, usize, Act)] = &[
    ("type", 30, |s, d, _| {
        if d.chance(60) {
            go(s, d)?;
        }
        for _ in 0..1 + d.below(12) {
            for c in d.pick(&WORDS).chars() {
                edit(s, editing::Edit::Insert(c.to_string()))?;
            }
        }
        Ok(())
    }),
    ("type over", 6, |s, d, _| {
        choose(s, d)?;
        edit(s, editing::Edit::Insert(d.pick(&WORDS).into()))
    }),
    ("keys", 24, |s, d, _| {
        use editing::Edit::*;
        if d.chance(70) {
            go(s, d)?;
        }
        for _ in 0..1 + d.below(5) {
            let key = match d.below(13) {
                0 | 1 => Paragraph,
                2 => LineBreak,
                3..=5 => Backspace,
                6 | 7 => Delete,
                8 => DeleteWordBack,
                9 => DeleteWordForward,
                10 => Tab,
                11 => BackTab,
                _ => NonBreakingSpace,
            };
            edit(s, key)?;
        }
        Ok(())
    }),
    ("delete selection", 6, |s, d, _| {
        choose(s, d)?;
        edit(s, editing::Edit::Delete)
    }),
    ("move paragraph", 4, |s, d, _| {
        go(s, d)?;
        edit(
            s,
            if d.chance(50) {
                editing::Edit::MoveParagraphUp
            } else {
                editing::Edit::MoveParagraphDown
            },
        )
    }),
    ("symbol", 3, |s, d, _| {
        go(s, d)?;
        edit(
            s,
            if d.chance(50) {
                editing::Edit::Symbol(d.pick(&["€", "→", "🎉", "½"]).into())
            } else {
                editing::Edit::Date("29 de diciembre de 2026".into())
            },
        )
    }),
    ("paste text", 5, |s, d, _| {
        go(s, d)?;
        edit(
            s,
            editing::Edit::Paste(
                d.pick(&["una\ndos\n\ntres", "a\tb\nc\td\n", "solo", "\n"])
                    .into(),
            ),
        )
    }),
    ("copy and paste", 10, |s, d, _| {
        choose(s, d)?;
        let cut = d.chance(40);
        run(s, if cut { "edit.cut" } else { "edit.copy" }, json!({}))?;
        go(s, d)?;
        run(s, "edit.paste", json!({}))
    }),
    ("format", 24, |s, d, _| {
        use formatting::Format::*;
        choose(s, d)?;
        let all = [
            Bold,
            Italic,
            Underline,
            Strikethrough,
            Subscript,
            Superscript,
            NextCase,
            Normal,
            NoSpacing,
            Heading1,
            Heading2,
            Heading3,
            AlignLeft,
            AlignCenter,
            AlignRight,
            Justify,
            FontSize(18),
            Bullets,
            Numbering,
            Indent,
            Outdent,
            SingleSpacing,
            DoubleSpacing,
        ];
        formatting::apply(s, all[d.below(all.len())])
    }),
    ("look", 10, |s, d, _| {
        choose(s, d)?;
        match d.below(9) {
            0 => formatting::size(s, 9.5),
            1 => formatting::font(s, d.pick(&["Verdana", "Inter", "Times New Roman"])),
            2 => run(s, "format.color", json!({"color": "C01C28"})),
            3 => run(s, "format.highlight", json!({"color": "yellow"})),
            4 => run(s, "format.clear", json!({})),
            5 => run(s, "para.reset", json!({})),
            6 => run(
                s,
                "para.shading",
                json!({"color": "3584E4", "paragraph": true}),
            ),
            7 => run(s, "para.pageBreakBefore", json!({})),
            _ => run(s, "para.multilevel", json!({})),
        }
    }),
    ("style", 8, |s, d, _| {
        choose(s, d)?;
        let list = styles::list(s);
        if list.is_empty() {
            return Err("no styles".into());
        }
        let id = list[d.below(list.len())].id.clone();
        let change = match d.below(8) {
            0 => styles::Edit::Update(id),
            1 => styles::Edit::Create(format!("Mío {}", d.below(1000))),
            2 => styles::Edit::Delete(id),
            _ => styles::Edit::Apply(id),
        };
        styles::edit(s, change).map(|_| ())
    }),
    ("list step", 5, |s, d, _| {
        go(s, d)?;
        list_levels::step(s, d.chance(60))
    }),
    ("new table", 4, |s, d, _| {
        go(s, d)?;
        run(
            s,
            "insert.table",
            json!({"rows": 1 + d.below(4), "cols": 1 + d.below(4)}),
        )?;
        for _ in 0..d.below(5) {
            edit(s, editing::Edit::Insert("7".into()))?;
            tables::navigate(s, false, false)?;
        }
        Ok(())
    }),
    ("table", 22, |s, d, _| {
        into_table(s, d)?;
        let simple = [
            "table.insertRowAbove",
            "table.insertRowBelow",
            "table.insertColumnLeft",
            "table.insertColumnRight",
            "table.deleteRow",
            "table.deleteColumn",
            "table.distributeColumns",
            "table.distributeRows",
            "table.splitTable",
            "table.joinNext",
            "table.deleteTable",
        ];
        match d.below(20) {
            i if i < simple.len() => run(s, simple[i], json!({})),
            11 => run(s, "table.split", json!({"columns": 2, "rows": 2})),
            12 => run(
                s,
                "table.shading",
                json!({"color": d.pick(&["1C71D8", "FFFFFF"])}),
            ),
            13 => table_data::sort(s, 0, d.chance(50), d.chance(50)),
            14 => table_data::to_text(s),
            15 => table_data::calculate(s, table_data::Calculation::Sum),
            16 => tables::navigate(s, d.chance(30), false).map(|_| ()),
            17 => tables::clear_contents(s),
            _ => {
                run(
                    s,
                    d.pick(&["table.selectRow", "table.selectColumn"]),
                    json!({}),
                )?;
                run(
                    s,
                    d.pick(&["table.merge", "table.merge", "edit.copy"]),
                    json!({}),
                )
            }
        }
    }),
    ("text to table", 2, |s, d, _| {
        choose(s, d)?;
        table_data::from_text(s)
    }),
    ("new picture", 3, |s, d, picture| {
        go(s, d)?;
        pictures::insert(s, picture)
    }),
    ("picture", 9, |s, d, _| {
        let pos = object(s, d, |o| {
            matches!(o, wordcraft_doc::InlineObject::Image { .. })
        })?;
        pictures::select(s, &pos)?;
        match d.below(7) {
            0 => pictures::resize(s, 20.0 + d.below(300) as f32, 60.0, true, true),
            1 => pictures::arrange(s, &json!({"wrap": "square", "align": "right"})),
            2 => pictures::arrange(s, &json!({"wrap": "inline"})),
            3 => pictures::set_tone(s, pictures::Tone::Brightness, 30.0),
            4 => pictures::original(s),
            5 => run(s, "object.altText", json!({"text": "Una foto"})),
            _ => pictures::delete(s),
        }
    }),
    ("shape", 4, |s, d, _| {
        go(s, d)?;
        if d.chance(50) {
            drawings::insert_text_box(s)?;
            return edit(s, editing::Edit::Insert("En el cuadro".into()));
        }
        drawings::insert_shape(s, d.pick(&["arrow", "line", "rectangle", "ellipse"]))
    }),
    ("change shape", 4, |s, d, _| {
        let pos = object(s, d, |o| {
            matches!(o, wordcraft_doc::InlineObject::Shape { .. })
        })?;
        drawings::select(s, &pos)?;
        if d.chance(30) {
            return drawings::delete(s);
        }
        let mut look = drawings::look(s).ok_or("no look")?;
        look.stroke_width = 3.0;
        look.rotation = d.below(360) as f32;
        look.width += 10.0;
        drawings::set_look(s, &look).map(|_| ())
    }),
    ("note", 7, |s, d, _| {
        go(s, d)?;
        references::insert_footnote(s)?;
        edit(s, editing::Edit::Insert("Lo dice la nota".into()))?;
        if d.chance(20) {
            edit(s, editing::Edit::Paragraph)?;
        }
        references::return_to_reference(s)
    }),
    ("comment", 7, |s, d, _| {
        let all = annotations::comments(s);
        if all.is_empty() || d.chance(40) {
            choose(s, d)?;
            return annotations::add_comment(s, "¿Seguro?");
        }
        let id = all[d.below(all.len())].id;
        match d.below(4) {
            0 => annotations::reply(s, id, "Sí"),
            1 => annotations::resolve(s, id, true),
            2 => annotations::edit_comment(s, id, "Mejor así"),
            _ => annotations::delete_comment(s, id),
        }
    }),
    ("track changes", 5, |s, d, _| {
        let on = d.chance(60);
        run(s, "review.trackChanges", json!({"value": on}))
    }),
    ("resolve change", 9, |s, d, _| {
        if d.chance(8) {
            return review::resolve_all(s, d.chance(50));
        }
        let all = review::changes(s)?;
        if all.is_empty() {
            return Err("no changes".into());
        }
        review::resolve(s, &all[d.below(all.len())], d.chance(50))
    }),
    ("link", 4, |s, d, _| {
        choose(s, d)?;
        links::apply(s, "https://example.org/a?b=1&c=2").map(|_| ())
    }),
    ("bookmark", 3, |s, d, _| {
        choose(s, d)?;
        annotations::add_bookmark(s, &format!("marca{}", d.below(30)))
    }),
    ("equation", 3, |s, d, _| {
        go(s, d)?;
        let notation = equations::Notation::UnicodeMath;
        equations::apply(s, "x=(a+b)/2", notation, d.chance(50))
    }),
    ("caption", 2, |s, d, _| {
        let pos = object(s, d, |o| {
            matches!(o, wordcraft_doc::InlineObject::Image { .. })
        })?;
        pictures::select(s, &pos)?;
        references::insert_caption(s)
    }),
    ("index", 3, |s, d, _| {
        if d.chance(60) {
            return references::update(s);
        }
        go(s, d)?;
        references::insert_toc(s, &json!({"levels": 3}))
    }),
    ("break", 5, |s, d, _| {
        go(s, d)?;
        let kind = d.pick(&["page", "column", "nextPage", "continuous", "oddPage"]);
        run(s, "layout.break", json!({"kind": kind}))
    }),
    ("columns", 2, |s, d, _| {
        go(s, d)?;
        run(s, "layout.columns", json!({"count": 1 + d.below(3)}))
    }),
    ("header", 5, |s, d, _| {
        let page = d.below(s.layout().pages.len());
        let region = if d.chance(50) {
            header_footer::Region::Header
        } else {
            header_footer::Region::Footer
        };
        header_footer::enter(s, page, region)?;
        edit(s, editing::Edit::Insert("Informe".into()))?;
        header_footer::close(s).map(|_| ())
    }),
    ("page number", 2, |s, d, _| {
        let page = d.below(s.layout().pages.len());
        header_footer::insert_number(
            s,
            page,
            header_footer::NumberPosition::Footer,
            "center",
            d.chance(50),
        )
        .map(|_| ())
    }),
    ("replace all", 3, |s, d, _| {
        let (from, to) = [("a", "á"), ("de", "of"), ("casa", ""), ("e", "ee")][d.below(4)];
        search::replace_all(s, from, to, d.chance(50)).map(|_| ())
    }),
    ("clean", 1, |s, _, _| cleaning::clean(s).map(|_| ())),
    ("drop cap", 1, |s, d, _| {
        go(s, d)?;
        run(s, "insert.dropCap", json!({}))
    }),
    ("undo a few", 8, |s, d, _| {
        history::travel(s, false, 1 + d.below(4)).map(|_| ())
    }),
    ("redo a few", 5, |s, d, _| {
        history::travel(s, true, 1 + d.below(4)).map(|_| ())
    }),
    ("two at once", 2, |s, d, _| {
        go(s, d)?;
        operations::atomic(s, "Dos", |s| {
            edit(s, editing::Edit::Insert("uno".into()))?;
            edit(s, editing::Edit::Paragraph)
        })
    }),
];

fn memory() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find(|l| l.starts_with("VmRSS:"));
    line.and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
        .unwrap_or(0)
        / 1024
}

/// Where two documents differ, for a report.
fn difference(a: &Document, b: &Document) -> Value {
    let mut out = BTreeMap::new();
    let (x, y) = (json!(a), json!(b));
    shape::keys(&x, &y, "", &mut out);
    let paths: Vec<_> = out.into_iter().take(12).collect();
    json!(paths)
}
/// The names of what saving changed, leaving out what `known` has.
fn lost(a: &Document, b: &Document) -> BTreeMap<String, Value> {
    let change = shape::both(&shape::shape(a), &shape::shape(b));
    let mut out = BTreeMap::new();
    for part in ["body", "parts"] {
        for (kind, value) in change[part].as_object().into_iter().flatten() {
            match value.as_object().filter(|_| kind == "format") {
                Some(names) => {
                    for (name, n) in names {
                        out.insert(format!("{part} {name}"), n.clone());
                    }
                }
                None => {
                    out.insert(format!("{part} {kind}"), value.clone());
                }
            }
        }
    }
    let comments = |d: &Document| {
        let mut all: Vec<_> = d
            .comments
            .values()
            .map(|c| json!(c)["text"].to_string())
            .collect();
        all.sort();
        all
    };
    if a.comments.len() != b.comments.len() || comments(a) != comments(b) {
        out.insert(
            "comments".into(),
            json!([a.comments.len(), b.comments.len()]),
        );
    }
    out
}

fn pick(dice: &mut Dice) -> &'static (&'static str, usize, Act) {
    let mut roll = dice.below(ACTS.iter().map(|a| a.1).sum());
    ACTS.iter()
        .find(|a| {
            let hit = roll < a.1;
            roll = roll.saturating_sub(a.1);
            hit
        })
        .unwrap()
}

/// A number for all that a document holds.
fn sum(doc: &Document) -> Result<u64, String> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    let all = serde_json::to_vec(doc).map_err(|e| e.to_string())?;
    all.hash(&mut hasher);
    Ok(hasher.finish())
}

/// Edit with the recovery copy on, and save now and then, until someone stops the program. Each
/// line tells when a state was reached, and which.
fn until_killed(input: &Path, root: &Path, seed: u64, picture: &str) -> Outcome {
    let start = std::time::Instant::now();
    let mut dice = Dice(seed);
    let mut s = wordcraft_gnome::open_document(input)?;
    s.enable_recovery(root.join("recovery"), std::sync::Arc::new(|| {}))?;
    while !s.recovery_ready() {
        s.recovery_tick();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    println!("ready");
    for n in 0.. {
        let act = pick(&mut dice);
        let _ = act.2(&mut s, &mut dice, Path::new(picture));
        s.layout();
        // Said before the copy can be made, so that no copy holds a state not told here.
        println!("{} {} {}", start.elapsed().as_millis(), sum(&s.doc)?, act.0);
        s.recovery_tick();
        if let Some(error) = s.recovery_error() {
            println!("error {error}");
        }
        if n % 8 == 7 {
            // Beside the document, as a copy: saving the document itself ends its recovery copy.
            let mut copy = Session::new(s.doc.clone());
            saving::save(&mut copy, &root.join("saved.docx"))?;
            println!("saved");
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    Ok(())
}

/// What is left after that.
fn after_kill(root: &Path) -> Result<Value, String> {
    let found = wordcraft_gnome::recovery::inventory(&root.join("recovery"))?;
    let mut copies = Vec::new();
    for document in &found.documents {
        let restored = wordcraft_gnome::recovery::restore(&root.join("recovery"), &document.id)?;
        copies.push(sum(&restored.doc)?.to_string());
    }
    let saved = root.join("saved.docx");
    let saved = saved
        .exists()
        .then(|| wordcraft_gnome::open_document(&saved).err());
    Ok(json!({"copies": copies, "warning": found.warning, "saved": saved}))
}

struct Report {
    found: Vec<Value>,
    done: BTreeMap<&'static str, [usize; 2]>,
}

fn session(args: &[String], report: &mut Report, facts: &mut Map<String, Value>) -> Outcome {
    let (input, out) = (Path::new(&args[0]), Path::new(&args[1]));
    let number = |i: usize| args[i].parse::<u64>().unwrap();
    let mut dice = Dice(number(2));
    let (rounds, edits) = (number(3), number(4) as usize);
    let kind = args.get(5).map_or("docx", String::as_str);
    let picture = args.get(6).map_or("picture.png", String::as_str);
    let trace = std::env::var_os("LEAF_TRACE").is_some();
    let stem = input.file_stem().unwrap().to_str().unwrap();
    let file = out.join(format!("{stem}-{}.{kind}", args[2]));

    // Start from a file Leaf wrote, so that what a first save changes is not counted.
    let mut s = wordcraft_gnome::open_document(input)?;
    if s.doc.settings.protection.is_some() {
        return Err("protected".into());
    }
    saving::save(&mut s, &file)?;
    let first = wordcraft_gnome::open_document(&file)?;
    saving::save(&mut s, &file)?;
    let mut s = wordcraft_gnome::open_document(&file)?;
    // What this file always changes, whatever is done to it.
    let known = lost(&first.doc, &s.doc);
    facts.insert("known".into(), json!(known.len()));
    let mut sizes = Vec::new();

    for round in 0..rounds {
        eprintln!("round {round}");
        s.close_typing();
        let start = s.undo_mark();
        let mut steps: Vec<(u64, Document, String)> =
            vec![(start, s.doc.clone(), "nothing".into())];
        for n in 0..edits {
            let act = pick(&mut dice);
            eprintln!("{round}.{n} {}", act.0);
            let before = s.doc.clone();
            let mark = s.undo_mark();
            s.close_typing();
            let result = act.2(&mut s, &mut dice, Path::new(picture));
            if trace {
                eprintln!("   {result:?} {:?} mark {}", s.sel, s.undo_mark());
            }
            let count = report.done.entry(act.0).or_default();
            count[usize::from(result.is_err())] += 1;
            if s.undo_mark() == mark && s.doc != before && !act.0.starts_with("redo") {
                report.found.push(
                    json!({"what": "change without undo", "at": format!("{round}.{n}"),
                    "act": act.0, "error": result.err(), "where": difference(&before, &s.doc)}),
                );
                return Ok(());
            }
            s.layout();
            // Undoing back over an earlier edit takes its step away.
            let now = s.undo_mark();
            steps.retain(|step| step.0 < now);
            steps.push((now, s.doc.clone(), format!("{round}.{n} {}", act.0)));
        }
        // An edit made of several steps leaves marks between: only the known ones are compared.
        let last = s.doc.clone();
        if s.undo_mark() < start {
            // The random undos went back past this round.
            continue;
        }
        let mut undone = 0;
        while s.undo_mark() > start {
            let from = steps
                .iter()
                .rev()
                .find(|x| x.0 == s.undo_mark())
                .map(|x| x.2.clone());
            if history::travel(&mut s, false, 1)? == 0 {
                report
                    .found
                    .push(json!({"what": "undo runs out", "round": round}));
                return Ok(());
            }
            undone += 1;
            s.layout();
            let mark = s.undo_mark();
            if let Some(step) = steps.iter().rev().find(|x| x.0 == mark)
                && step.1 != s.doc
            {
                report
                    .found
                    .push(json!({"what": "undo differs", "at": from, "after": step.2,
                    "where": difference(&step.1, &s.doc)}));
                return Ok(());
            }
        }
        history::travel(&mut s, true, undone)?;
        if s.doc != last {
            report.found.push(
                json!({"what": "redo differs", "round": round, "where": difference(&last, &s.doc)}),
            );
            return Ok(());
        }
        // The page as kept up to date edit by edit, and laid out from nothing.
        let shown = s.layout().pages.len();
        let mut fresh = Session::new(s.doc.clone());
        let anew = fresh.layout().pages.len();
        if shown != anew {
            report.found.push(
                json!({"what": "layout differs", "round": round, "pages": [shown, anew],
                "acts": steps.iter().map(|x| x.2.clone()).collect::<Vec<_>>()}),
            );
        }
        let page = dice.below(shown);
        if let Err(e) = wordcraft_gnome::render_page(&mut s, page, 0.5) {
            report
                .found
                .push(json!({"what": "page not drawn", "round": round, "error": e}));
        }
        eprintln!("{round} save");
        if let Err(e) = saving::save(&mut s, &file) {
            report
                .found
                .push(json!({"what": "not saved", "round": round, "error": e}));
            if kind == "docx" {
                return Ok(());
            }
            history::travel(&mut s, false, undone)?;
            continue;
        }
        let again = match wordcraft_gnome::open_document(&file) {
            Ok(again) => again,
            Err(e) => {
                report
                    .found
                    .push(json!({"what": "not opened again", "round": round, "error": e}));
                return Ok(());
            }
        };
        let mut gone = lost(&s.doc, &again.doc);
        gone.retain(|k, _| !known.contains_key(k));
        if !gone.is_empty() {
            report.found.push(
                json!({"what": "saving changed", "round": round, "changes": gone,
                "acts": steps.iter().map(|x| x.2.clone()).collect::<Vec<_>>()}),
            );
        }
        // With the size of the document: only what grows without it is a leak.
        let letters = s.doc.plain_text(StoryRef::Body).len();
        sizes.push(json!([memory(), s.layout().pages.len(), letters]));
        if dice.chance(50) {
            s = again;
        }
    }
    facts.insert("memory".into(), json!(sizes));
    facts.insert("pages".into(), json!(s.layout().pages.len()));
    if !trace {
        let _ = std::fs::remove_file(&file);
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args[0].as_str() {
        "until-killed" => {
            let seed = args[3].parse().unwrap();
            println!(
                "{:?}",
                until_killed(Path::new(&args[1]), Path::new(&args[2]), seed, &args[4])
            );
            return;
        }
        "after-kill" => {
            println!("{}", json!(after_kill(Path::new(&args[1]))));
            return;
        }
        _ => {}
    }
    let mut report = Report {
        found: Vec::new(),
        done: BTreeMap::new(),
    };
    let mut facts = Map::new();
    let name = Path::new(&args[0]).file_name().unwrap().to_str();
    facts.insert("f".into(), json!(name));
    facts.insert("seed".into(), json!(args[2]));
    if let Err(e) = session(&args, &mut report, &mut facts) {
        facts.insert("stopped".into(), json!(e));
    }
    facts.insert("found".into(), json!(report.found));
    facts.insert("done".into(), json!(report.done));
    println!("{}", Value::Object(facts));
}
