//! Shapes, text boxes and the comparison of two versions.
use wordcraft_doc::{Document, StoryRef, para::Wrap};
use wordcraft_engine::Session;
use wordcraft_gnome::{comparison, drawings, open_document, saving};

fn folder(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("leaf-drawings-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}
fn body(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}

fn only_object(s: &Session) -> wordcraft_doc::Pos {
    let mut pos = s.doc.start_of(StoryRef::Body);
    let paragraph = s.doc.para_at(&pos).unwrap();
    pos.off = paragraph.object_offsets()[0];
    pos
}

#[test]
fn every_shape_is_drawn_selected_and_kept_in_both_formats() {
    let folder = folder("shapes");
    for name in drawings::SHAPES {
        let mut s = Session::new(Document::from_text("some text"));
        s.run("select.all", &serde_json::json!({})).unwrap();
        drawings::insert_shape(&mut s, name).unwrap();
        assert!(body(&s).contains("some text"), "{name}");
        assert!(drawings::shape(&s).is_some(), "{name}");
        assert_eq!(drawings::can_fill(&s), !["arrow", "line"].contains(&name));
        for extension in ["docx", "odt"] {
            let path = folder.join(format!("{name}.{extension}"));
            saving::save(&mut s, &path).unwrap();
            let opened = open_document(&path).unwrap();
            let shapes = opened.doc.body.iter().filter_map(|b| b.as_para());
            let shapes = shapes
                .flat_map(|p| p.objects.iter())
                .filter(|o| o.is_drawing());
            assert_eq!(shapes.count(), 1, "{name}.{extension}");
        }
        s.run("edit.undo", &serde_json::json!({})).unwrap();
        assert!(!body(&s).contains('\u{fffc}'), "{name} is one undo step");
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_look_of_a_shape_changes_in_one_step() {
    let mut s = Session::new(Document::from_text("text"));
    drawings::insert_shape(&mut s, "rectangle").unwrap();
    let old = drawings::look(&s).unwrap();
    let new = drawings::Look {
        fill: None,
        stroke: Some("C01C28".into()),
        stroke_width: 3.,
        width: 200.,
        height: 50.,
        rotation: 30.,
        wrap: Wrap::BehindText,
    };
    assert!(drawings::set_look(&mut s, &new).unwrap());
    assert_eq!(drawings::look(&s).unwrap(), new);
    assert!(!drawings::set_look(&mut s, &new).unwrap());
    s.run("edit.undo", &serde_json::json!({})).unwrap();
    let pos = only_object(&s);
    drawings::select(&mut s, &pos).unwrap();
    assert_eq!(drawings::look(&s).unwrap(), old);
    drawings::flip(&mut s, true).unwrap();
    drawings::delete(&mut s).unwrap();
    assert_eq!(body(&s).trim(), "text");
}

#[test]
fn a_text_box_takes_what_is_typed_and_its_border_selects_it() {
    let mut s = Session::new(Document::from_text("around the box"));
    drawings::insert_text_box(&mut s).unwrap();
    s.run("text.insert", &serde_json::json!({"text": "inside"}))
        .unwrap();
    assert!(!body(&s).contains("inside"));
    let StoryRef::Part(id) = s.sel.focus.story else {
        panic!("the caret is not in the box")
    };
    assert_eq!(s.doc.plain_text(StoryRef::Part(id)).trim(), "inside");
    let layout = s.layout();
    let pos = only_object(&s);
    let hit = layout.object(&pos, 0).unwrap();
    let r = hit.rect;
    let grab = |x, y| drawings::at(&s, &layout, 0, (x, y), drawings::BORDER);
    assert_eq!(grab(r.x + 1., r.y + r.h / 2.), Some(pos.clone()));
    assert_eq!(grab(r.x + r.w / 2., r.y + r.h / 2.), None);
    let inside = wordcraft_gnome::header_footer::probe(&mut s, 0, r.x + 20., r.y + 15.).unwrap();
    assert_eq!(inside.story, StoryRef::Part(id));
}

#[test]
fn comparing_shows_the_changes_and_touches_neither_document() {
    let folder = folder("compare");
    let path = folder.join("earlier.docx");
    let mut s = Session::new(Document::from_text("One two three\nThe same line"));
    saving::save(&mut s, &path).unwrap();
    let file = std::fs::read(&path).unwrap();
    assert_eq!(comparison::compare(&path, &s).unwrap().1, 0);
    let end = s.doc.start_of(StoryRef::Body);
    wordcraft_gnome::selection::set_caret(&mut s, &end, false).unwrap();
    s.run("text.insert", &serde_json::json!({"text": "Zero "}))
        .unwrap();
    let before = (body(&s), s.path.clone(), s.dirty);
    let (mut result, changes) = comparison::compare(&path, &s).unwrap();
    assert!(changes > 0);
    assert_eq!(result.path, None);
    assert_eq!((body(&s), s.path.clone(), s.dirty), before);
    assert_eq!(std::fs::read(&path).unwrap(), file);
    assert!(
        !wordcraft_gnome::review::changes(&mut result)
            .unwrap()
            .is_empty()
    );
    result
        .run("review.rejectAll", &serde_json::json!({}))
        .unwrap();
    assert!(body(&result).starts_with("One two"));
    saving::set_password(&mut s, Some("secret")).unwrap();
    assert!(comparison::compare(&path, &s).is_err());
    std::fs::remove_dir_all(folder).unwrap();
}
