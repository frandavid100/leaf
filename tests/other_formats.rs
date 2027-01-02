//! Passwords, and documents in formats other than DOCX and ODT.
use serde_json::json;
use std::path::PathBuf;
use wordcraft_doc::{Document, StoryRef};
use wordcraft_engine::{Session, io};
use wordcraft_gnome::losses::Part;
use wordcraft_gnome::{can_open, open_document, open_protected, saving, simple_formats, templates};

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("leaf-formats-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}
fn body(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}

#[test]
fn a_password_encrypts_the_file_until_it_is_removed() {
    let folder = folder("password");
    for extension in ["docx", "odt"] {
        let path = folder.join(format!("secret.{extension}"));
        let mut s = Session::new(Document::from_text("a very private matter"));
        saving::set_password(&mut s, Some("contraseña")).unwrap();
        assert!(s.dirty, "the change must be saved");
        saving::save(&mut s, &path).unwrap();
        let error = open_document(&path).err().unwrap();
        assert!(io::needs_password(&error), "{error}");
        let error = open_protected(&path, Some("other")).err().unwrap();
        assert!(io::wrong_password(&error), "{error}");
        let mut opened = open_protected(&path, Some("contraseña")).unwrap();
        assert!(body(&opened).contains("private matter"));
        // Saving again keeps it, and a template would not.
        opened.run("text.insert", &json!({"text": "x"})).unwrap();
        saving::save(&mut opened, &path).unwrap();
        assert!(open_document(&path).is_err());
        assert!(templates::save(&opened, &folder.join("t.dotx")).is_err());
        assert!(!folder.join("t.dotx").exists());
        saving::set_password(&mut opened, None).unwrap();
        saving::save(&mut opened, &path).unwrap();
        assert!(body(&open_document(&path).unwrap()).contains("private matter"));
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn other_formats_are_exported_as_copies_and_opened_as_new_documents() {
    let folder = folder("formats");
    let mut s = Session::new(Document::from_text("Title\nSome bold text with ñ and €"));
    s.run("styles.apply", &json!({"style": "Heading1"}))
        .unwrap();
    let before = (s.path.clone(), s.dirty, s.rev());
    for extension in saving::EXPORTED {
        let path = folder.join(format!("copy.{extension}"));
        saving::export(&s, &path).unwrap();
        assert_eq!((s.path.clone(), s.dirty, s.rev()), before, "{extension}");
        let written = std::fs::read(&path).unwrap();
        assert!(can_open(&path));
        let mut opened = open_document(&path).unwrap();
        assert!(body(&opened).contains("text with ñ and €"), "{extension}");
        if simple_formats::format(&path).is_none() {
            assert_eq!(opened.path, None, "saving must not write over {extension}");
            assert!(saving::save(&mut opened, &path).is_err());
        } else {
            assert_eq!(opened.path.as_deref(), Some(path.as_path()));
            saving::save(&mut opened, &path).unwrap();
        }
        assert_eq!(std::fs::read(&path).unwrap(), written, "{extension}");
        if extension != "txt" {
            let first = &opened.doc.para_paths(StoryRef::Body)[0];
            let style = &opened.doc.para(StoryRef::Body, first).unwrap().props.style;
            assert_eq!(style.as_deref(), Some("Heading1"), "{extension}");
        }
    }
    assert!(saving::export(&s, &folder.join("copy.docx")).is_err());
    assert!(saving::export_as(&s, &folder.join("copy.docx"), "rtf").is_err());
    assert!(!folder.join("copy.docx").exists());
    // The format chosen first is used when the name says none, and that name stays.
    let unnamed = folder.join("copy v1.2");
    saving::export_as(&s, &unnamed, "rtf").unwrap();
    assert!(std::fs::read(&unnamed).unwrap().starts_with(b"{\\rtf"));
    let other = folder.join("other.MD");
    saving::export_as(&s, &other, "rtf").unwrap();
    assert!(std::fs::read(&other).unwrap().starts_with(b"# Title"));
    assert!(!can_open(&folder.join("a.exe")));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn markdown_and_rtf_are_saved_in_their_own_file() {
    let folder = folder("in-place");
    let source = "# Title\n\nA *plain* line with **weight**, `code` and [a link](http://x.y).\n\n\
        - one\n- two\n\n1. first\n2. second\n\n> quoted\n\n| a | b |\n|---|---|\n| 1 | 2 |\n";
    let markdown = folder.join("notes.md");
    std::fs::write(&markdown, source).unwrap();
    let rich = folder.join("notes.rtf");
    saving::export(&open_document(&markdown).unwrap(), &rich).unwrap();
    for path in [&markdown, &rich] {
        let mut s = open_document(path).unwrap();
        s.run("caret.docStart", &json!({})).unwrap();
        s.run("text.insert", &json!({"text": "New "})).unwrap();
        assert!(s.dirty);
        assert_eq!(simple_formats::dropped(&s, path).unwrap(), [], "{path:?}");
        saving::save(&mut s, path).unwrap();
        assert!(!s.dirty);
        assert_eq!(s.path.as_ref(), Some(path));
        let again = open_document(path).unwrap();
        assert!(body(&again).starts_with("New Title"), "{path:?}");
        assert_eq!(body(&again), body(&s), "{path:?}");
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn what_a_simple_format_leaves_out_is_known_before_saving() {
    let markdown = PathBuf::from("/nowhere/a.md");
    let rich = PathBuf::from("/nowhere/a.rtf");
    let picture = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    for (command, args, in_markdown, in_rich) in [
        ("format.bold", json!({}), None, None),
        (
            "format.color",
            json!({"color": "#ff0000"}),
            Some(Part::TextFormat),
            None,
        ),
        (
            "format.highlight",
            json!({"value": "yellow"}),
            Some(Part::TextFormat),
            None,
        ),
        (
            "para.alignCenter",
            json!({}),
            Some(Part::ParagraphFormat),
            None,
        ),
        ("para.bullets", json!({}), None, None),
        ("insert.pageBreak", json!({}), Some(Part::PageBreaks), None),
        (
            "insert.picture",
            json!({"data": picture}),
            Some(Part::Images),
            None,
        ),
        ("insert.textBox", json!({}), Some(Part::Shapes), None),
        (
            "insert.equation",
            json!({"linear": "x^2"}),
            Some(Part::Equations),
            Some(Part::Equations),
        ),
        (
            "insert.header",
            json!({"text": "Top"}),
            Some(Part::HeadersFooters),
            None,
        ),
        ("references.footnote", json!({}), Some(Part::Notes), None),
        (
            "review.newComment",
            json!({"text": "why"}),
            Some(Part::Comments),
            None,
        ),
        (
            "layout.orientation",
            json!({"value": "landscape"}),
            Some(Part::PageSetup),
            None,
        ),
    ] {
        let mut s = Session::new(Document::from_text("One line of text\nAnother"));
        if command.starts_with("insert.") || command.starts_with("references.") {
            s.run("caret.docEnd", &json!({})).unwrap();
        } else {
            s.run("select.all", &json!({})).unwrap();
        }
        s.run(command, &args).unwrap();
        for (path, expected) in [(&markdown, in_markdown), (&rich, in_rich)] {
            let found = simple_formats::dropped(&s, path).unwrap();
            assert_eq!(found, Vec::from_iter(expected), "{command} {path:?}");
        }
    }
    let mut s = Session::new(Document::from_text("Private"));
    saving::set_password(&mut s, Some("secret")).unwrap();
    assert_eq!(
        simple_formats::dropped(&s, &rich).unwrap(),
        [Part::Password]
    );
    assert_eq!(simple_formats::dropped(&s, &"a.docx".as_ref()).unwrap(), []);
}

/// A Markdown file is written as it was until the document changes, and then what Leaf does
/// not show is announced.
#[test]
fn what_leaf_does_not_show_of_a_file_is_announced() {
    let folder = folder("unread");
    for (name, source, part) in [
        (
            "comment.md",
            "Text\n\n<!-- a secret -->\n\nmore\n",
            Some(Part::HiddenText),
        ),
        (
            "code.md",
            "```rust\nfn main() {}\n```\n",
            Some(Part::HiddenText),
        ),
        (
            "image.md",
            "Text ![words](picture.png)\n",
            Some(Part::HiddenText),
        ),
        (
            "object.rtf",
            "{\\rtf1 Text {\\object\\objemb{\\*\\objdata 0105}{\\result shown}}\\par}",
            Some(Part::EmbeddedFiles),
        ),
        (
            "field.rtf",
            "{\\rtf1 On {\\field{\\*\\fldinst DATE }{\\fldrslt today}}\\par}",
            None,
        ),
        (
            "picture.rtf",
            "{\\rtf1 Text {\\pict\\wmetafile8 0100}\\par}",
            Some(Part::Images),
        ),
    ] {
        let path = folder.join(name);
        std::fs::write(&path, source).unwrap();
        let mut s = open_document(&path).unwrap();
        assert_eq!(simple_formats::dropped(&s, &path).unwrap(), [], "{name}");
        if name.ends_with("md") {
            saving::save(&mut s, &path).unwrap();
            assert_eq!(std::fs::read_to_string(&path).unwrap(), source);
        }
        s.run("text.insert", &json!({"text": "x"})).unwrap();
        assert_eq!(
            simple_formats::dropped(&s, &path).unwrap(),
            Vec::from_iter(part),
            "{name}"
        );
    }
    std::fs::remove_dir_all(folder).unwrap();
}

/// `old-index.doc` was made for this test: a contents of two linked entries, whose titles were
/// edited by hand, and its two headings.
#[test]
fn an_older_word_files_index_opens_as_its_entries() {
    let folder = folder("older-index");
    let path = folder.join("index.doc");
    std::fs::write(&path, include_bytes!("fixtures/old-index.doc")).unwrap();
    let mut s = open_document(&path).unwrap();
    let lines = [
        "Contents",
        "1. The kiln\t7",
        "2. The clay\t9",
        "The kiln",
        "Text",
        "The clay",
    ];
    let saved = folder.join("index.docx");
    for step in 0..2 {
        assert_eq!(s.doc.plain_text(StoryRef::Body), lines.join("\n"));
        let ranges = s.doc.field_ranges(StoryRef::Body);
        assert!(ranges.iter().any(|r| r.instr.starts_with("TOC")));
        let entry = s.doc.body[1].as_para().unwrap();
        assert!(entry.runs.iter().any(|r| r.props.link.is_some()));
        if step == 0 {
            saving::save(&mut s, &saved).unwrap();
            s = open_document(&saved).unwrap();
        }
    }
    std::fs::remove_dir_all(folder).unwrap();
}

/// `old-table.doc` was made for this test: a table whose second row, stored as Word sometimes
/// does, as cells inserted and then sized, has its division in another place.
#[test]
fn an_older_word_file_opens_as_a_new_document_with_its_table() {
    let folder = folder("older");
    let path = folder.join("table.doc");
    let original = include_bytes!("fixtures/old-table.doc");
    std::fs::write(&path, original).unwrap();
    let mut s = open_document(&path).unwrap();
    assert_eq!(s.path, None);
    assert!(saving::save(&mut s, &path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original);

    let spans = |s: &Session| -> Vec<Vec<u32>> {
        let table = s.doc.body.iter().find_map(|b| b.as_table()).unwrap();
        let cells = |r: &wordcraft_doc::Row| r.cells.iter().map(|c| c.props.span).collect();
        table.rows.iter().map(cells).collect()
    };
    assert_eq!(spans(&s), [[1, 3], [2, 1]].map(Vec::from));
    let copy = folder.join("table.docx");
    saving::save(&mut s, &copy).unwrap();
    assert_eq!(spans(&open_document(&copy).unwrap()), spans(&s));
    assert!(body(&s).contains("tail"));
    std::fs::remove_dir_all(folder).unwrap();
}

/// `old-formatting.doc` was made for this test, by the reader's own tests in
/// `vendor/craft-doc-binary`: shaded text in Welsh, a page number in a frame, a floating table with
/// an empty line at the end of a cell, a page break, columns and a page border.
#[test]
fn an_older_word_file_keeps_its_formatting_when_saved() {
    let folder = folder("older-formatting");
    let path = folder.join("formatting.doc");
    std::fs::write(&path, include_bytes!("fixtures/old-formatting.doc")).unwrap();
    let mut s = open_document(&path).unwrap();
    let copy = folder.join("formatting.docx");
    for step in 0..2 {
        let shaded = s.doc.body[0].as_para().unwrap();
        assert!(shaded.props.shading.is_some());
        assert_eq!(shaded.runs[0].props.lang.as_deref(), Some("cy-GB"));
        let frame = s.doc.body[1].as_para().unwrap().props.frame.as_ref();
        assert_eq!(frame.unwrap().x_align.as_deref(), Some("right"));
        let table = s.doc.body[2].as_table().unwrap();
        assert!(table.props.float.is_some() && table.props.indent.is_some());
        let lines = |cell: &wordcraft_doc::Cell| cell.blocks.len();
        assert_eq!(
            table.rows[0].cells.iter().map(lines).collect::<Vec<_>>(),
            [2, 1]
        );
        let settings = &s.doc.settings;
        assert!(settings.even_odd_headers && settings.split_page_break_mark);
        assert_eq!(s.doc.last_section.columns.count, 2);
        assert!(s.doc.last_section.page_borders.is_some());
        if step == 0 {
            saving::save(&mut s, &copy).unwrap();
            s = open_document(&copy).unwrap();
        }
    }
    std::fs::remove_dir_all(folder).unwrap();
}
