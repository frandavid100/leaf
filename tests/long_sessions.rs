//! What long use must not lose. The sessions themselves are run by `tools/long_sessions.py`.
use serde_json::{Value, json};
use wordcraft_doc::{Document, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{cleaning, search};

/// The history holds 500 steps. An action with more changes than that is still one of them.
#[test]
fn an_action_with_many_changes_is_undone_whole_and_keeps_the_earlier_steps() {
    let first = "one  two\n".repeat(700);
    type Action = fn(&mut Session);
    let actions: [Action; 2] = [
        |s| assert_eq!(search::replace_all(s, "one", "three", false).unwrap(), 700),
        |s| assert_eq!(cleaning::clean(s).unwrap().spaces, 700),
    ];
    for action in actions {
        let mut s = Session::new(Document::from_text(&first));
        let opened = s.doc.plain_text(StoryRef::Body);
        s.run("text.insert", &json!({"text": "Hello "})).unwrap();
        let typed = s.doc.plain_text(StoryRef::Body);
        action(&mut s);
        let changed = s.doc.plain_text(StoryRef::Body);
        assert_ne!(changed, typed);
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!(s.doc.plain_text(StoryRef::Body), typed);
        s.run("edit.redo", &json!({})).unwrap();
        assert_eq!(s.doc.plain_text(StoryRef::Body), changed);
        s.run("edit.undo", &json!({})).unwrap();
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!(s.doc.plain_text(StoryRef::Body), opened);
    }
}

/// The text with its formatting. Changes made in different seconds have different numbers.
fn body(s: &Session) -> Value {
    fn same_number(value: &mut Value) {
        match value {
            Value::Object(fields) => {
                for (name, field) in fields {
                    if (name == "ins" || name == "del") && field.is_number() {
                        *field = json!(0);
                    }
                    same_number(field);
                }
            }
            Value::Array(items) => items.iter_mut().for_each(same_number),
            _ => {}
        }
    }
    let mut body = json!(s.doc.body);
    same_number(&mut body);
    body
}

/// Many matches are not replaced with the command that replaces one: both must agree.
#[test]
fn replacing_all_matches_is_the_same_as_replacing_each() {
    use search::{Options, query_with, replace_with};
    let text = "one\ttwo one\nLa one, one\nمرحبا one\none\n\"one\" two";
    for (find, with, special) in [
        ("one", "three", false),
        ("one", "", false),
        ("one", "\"it's\" -- (c)", false),
        ("one", "a^tb^lc^pd", true),
        ("one", "a^^b^b", true),
        ("one^p", "x", true),
        ("one", "سلام", false),
    ] {
        for tracked in [false, true] {
            let options = Options {
                special,
                ..Default::default()
            };
            let new = || {
                let mut s = Session::new(Document::from_text(text));
                let (from, to) = (s.doc.start_of(StoryRef::Body), s.doc.end_of(StoryRef::Body));
                s.sel = wordcraft_engine::Selection {
                    anchor: from,
                    focus: to,
                };
                s.run("format.bold", &json!({})).unwrap();
                s.doc.settings.track_changes = tracked;
                s
            };
            let mut all = new();
            let hits = query_with(&mut all, find, &options, None).unwrap();
            assert!(hits.len() > 1);
            let done = replace_with(&mut all, &hits, find, with, &options, None);

            let mut each = new();
            let mut failed = false;
            for n in (0..hits.len()).rev() {
                let hits = query_with(&mut each, find, &options, None).unwrap();
                let one = std::slice::from_ref(&hits[n]);
                failed |= replace_with(&mut each, one, find, with, &options, None).is_err();
            }
            assert_eq!(done.is_err(), failed, "{with:?}");
            if failed {
                continue;
            }
            assert_ne!(body(&all), body(&new()), "{with:?}");
            assert_eq!(body(&all), body(&each), "{with:?}");
        }
    }
}

/// Word keeps the letter in a paragraph of its own before the one it starts.
#[test]
fn a_drop_cap_in_a_short_paragraph_keeps_the_paragraphs_apart() {
    let path = std::env::temp_dir().join(format!("leaf-drop-cap-{}.docx", std::process::id()));
    for first in ["A", "The ", "The first paragraph is longer than a word."] {
        let mut s = Session::new(Document::from_text(&format!("{first}\nSecond\nThird")));
        s.run("insert.dropCap", &json!({})).unwrap();
        for _ in 0..2 {
            wordcraft_gnome::saving::save(&mut s, &path).unwrap();
            s = wordcraft_gnome::open_document(&path).unwrap();
            let paragraphs: Vec<_> = s
                .doc
                .para_paths(StoryRef::Body)
                .iter()
                .map(|path| s.doc.para(StoryRef::Body, path).unwrap())
                .map(|p| (p.text.to_string(), p.props.drop_cap))
                .collect();
            let expected = [(first, Some(3)), ("Second", None), ("Third", None)];
            assert_eq!(
                paragraphs,
                expected.map(|(text, cap)| (text.to_owned(), cap))
            );
        }
    }
    std::fs::remove_file(path).unwrap();
}
