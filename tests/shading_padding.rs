//! Space between the text and the top and bottom of paragraph shading (#281).
use serde_json::json;
use wordcraft_doc::{Document, Pos, props::Rgb};
use wordcraft_engine::Session;
use wordcraft_engine::layout::Placed;
use wordcraft_gnome::{paragraph_borders, selection, shading_padding};

fn shaded() -> Session {
    let mut s = Session::new(Document::from_text("Before\nOne\nTwo\nAfter"));
    selection::select_range(&mut s, &Pos::body(1, 0), &Pos::body(2, 3)).unwrap();
    s.run("para.shading", &json!({"color":"DDDDDD","paragraph":true}))
        .unwrap();
    s
}

fn space(s: &Session, index: usize) -> [f32; 2] {
    let p = s.doc.para_at(&Pos::body(index, 0)).unwrap();
    let p = s.doc.styles.resolve_para(&p.props);
    shading_padding::space(p.borders, p.shading)
}

/// Top and height of each shaded area, on every page.
fn fills(s: &mut Session) -> Vec<(f32, f32)> {
    s.layout()
        .pages
        .iter()
        .flat_map(|p| p.items.iter())
        .filter_map(|item| match item {
            Placed::Fill { rect, .. } => Some((rect.y, rect.h)),
            _ => None,
        })
        .collect()
}

#[test]
fn two_paragraphs_become_one_block_with_space_only_at_its_ends() {
    let mut s = shaded();
    let plain = fills(&mut s);
    assert_eq!(plain.len(), 2, "without space there is a gap: {plain:?}");
    let text_height = plain[1].0 + plain[1].1 - plain[0].0;
    let before = s.doc.clone();
    let depth = s.undo_depth();
    shading_padding::set(&mut s, "top", 12.).unwrap();
    shading_padding::set(&mut s, "bottom", 6.).unwrap();
    assert_eq!(s.undo_depth(), depth + 2);
    let block = fills(&mut s);
    assert_eq!(block.len(), 1, "{block:?}");
    assert!(
        (block[0].1 - (text_height + 12. + 6. + 0.5)).abs() < 0.1,
        "{block:?}"
    );
    for i in [1, 2] {
        assert_eq!(space(&s, i), [12., 6.]);
        let p = &s.doc.para_at(&Pos::body(i, 0)).unwrap().props;
        assert_eq!(
            (p.align, p.indent_left, p.space_before, p.space_after),
            (None, None, None, None)
        );
    }
    assert_eq!(space(&s, 0), [0.; 2]);

    for name in ["shade.docx", "shade.odt"] {
        let path = std::env::temp_dir().join(format!("leaf-281-{}-{name}", std::process::id()));
        wordcraft_gnome::saving::save(&mut s, &path).unwrap();
        let mut reopened = wordcraft_gnome::open_document(&path).unwrap();
        assert_eq!(space(&reopened, 1), [12., 6.], "{name}");
        assert_eq!(fills(&mut reopened).len(), 1, "{name}");
        std::fs::remove_file(path).unwrap();
    }
    s.run("edit.undo", &json!({})).unwrap();
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
}

#[test]
fn space_follows_the_shading_and_leaves_visible_borders_alone() {
    let mut s = shaded();
    shading_padding::set(&mut s, "top", 10.).unwrap();
    shading_padding::set(&mut s, "bottom", 10.).unwrap();
    let shade = |s: &mut Session, color: serde_json::Value| {
        let depth = s.undo_depth();
        shading_padding::format(s, "para.shading", &json!({"color":color,"paragraph":true}))
            .unwrap();
        assert_eq!(s.undo_depth(), depth + 1);
    };
    shade(&mut s, json!("FFFF00"));
    let borders = |s: &Session| {
        s.doc
            .para_at(&Pos::body(1, 0))
            .unwrap()
            .props
            .borders
            .unwrap()
    };
    assert_eq!(borders(&s).top.unwrap().color, Rgb::parse("FFFF00"));
    assert_eq!(space(&s, 2), [10., 10.]);

    // A red line at the bottom, thicker; the space on top is not a line to edit.
    let red = json!({"width":1.0,"color":"FF0000"});
    paragraph_borders::change(&mut s, Some("bottom"), None, &red).unwrap();
    paragraph_borders::change(&mut s, None, Some(&("width", json!(2.0))), &red).unwrap();
    assert_eq!(borders(&s).top.unwrap().width, 0.25);
    assert_eq!(borders(&s).bottom.unwrap().width, 2.);
    assert_eq!(borders(&s).bottom.unwrap().color, Rgb::parse("FF0000"));
    assert_eq!(space(&s, 1), [10., 10.]);
    shading_padding::set(&mut s, "bottom", 0.).unwrap();
    assert!(borders(&s).bottom.unwrap().is_visible());
    assert_eq!(space(&s, 1), [10., 0.]);
    paragraph_borders::change(&mut s, Some("none"), None, &red).unwrap();
    assert!(borders(&s).bottom.is_none());
    assert_eq!(space(&s, 1), [10., 0.]);

    // A border chosen in the shading's own colour is still a border.
    let same = json!({"width":0.5,"color":"FFFF00"});
    paragraph_borders::change(&mut s, Some("bottom"), None, &same).unwrap();
    let mut visible = borders(&s);
    shading_padding::take(&mut visible, Rgb::parse("FFFF00"));
    assert!(visible.top.is_none() && visible.bottom.is_some());
    paragraph_borders::change(&mut s, Some("none"), None, &same).unwrap();

    // Without shading nothing is left behind.
    shade(&mut s, json!(null));
    assert!(!borders(&s).takes_room());
    let before = s.doc.clone();
    shading_padding::set(&mut s, "top", 5.).unwrap();
    assert_eq!(space(&s, 1), [0.; 2]);
    assert!(!borders(&s).takes_room());
    assert!(shading_padding::set(&mut s, "top", 32.).is_err());
    assert_eq!(
        s.doc.plain_text(wordcraft_doc::StoryRef::Body),
        before.plain_text(wordcraft_doc::StoryRef::Body)
    );
}

#[test]
fn different_fills_do_not_join_and_a_page_break_adds_no_space_inside_the_text() {
    let mut s = shaded();
    shading_padding::set(&mut s, "top", 8.).unwrap();
    shading_padding::set(&mut s, "bottom", 8.).unwrap();
    selection::set_caret(&mut s, &Pos::body(2, 0), false).unwrap();
    shading_padding::format(
        &mut s,
        "para.shading",
        &json!({"color":"FFFF00","paragraph":true}),
    )
    .unwrap();
    assert_eq!(fills(&mut s).len(), 2);
    assert_eq!([space(&s, 1), space(&s, 2)], [[8., 8.], [8., 8.]]);

    let mut s = Session::new(Document::from_text(&"Shaded words. ".repeat(900)));
    s.run("para.shading", &json!({"color":"DDDDDD","paragraph":true}))
        .unwrap();
    let plain: f32 = fills(&mut s).iter().map(|f| f.1).sum();
    shading_padding::set(&mut s, "top", 8.).unwrap();
    shading_padding::set(&mut s, "bottom", 8.).unwrap();
    assert!(s.layout().pages.len() > 1);
    let spaced: f32 = fills(&mut s).iter().map(|f| f.1).sum();
    assert!((spaced - plain - 16.5).abs() < 0.2, "{plain} {spaced}");
}
