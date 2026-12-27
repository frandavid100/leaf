use serde_json::json;
use wordcraft_doc::{Document, StoryRef, para::InlineObject};
use wordcraft_engine::Session;
use wordcraft_gnome::pictures;
#[test]
fn crop_rotation_and_alternative_metadata_keep_source_data_and_round_trip_docx() {
    let mut s = Session::new(Document::new());
    let data =
        wordcraft_engine::cmd::insert::base64_decode(include_str!("fixtures/picture.b64")).unwrap();
    pictures::insert_data(&mut s, &data).unwrap();
    let media = s.doc.media.clone();
    let before = s.doc.clone();
    let depth = s.undo_depth();
    s.run(
        "object.altText",
        &json!({"text":"A blue rectangle","decorative":true}),
    )
    .unwrap();
    s.run("arrange.rotate", &json!({"direction":"right"}))
        .unwrap();
    s.run("picture.crop", &json!({"left":0.1,"right":0.15}))
        .unwrap();
    assert_eq!(
        s.doc.media, media,
        "crop and rotation preserve original image bytes"
    );
    let bytes = wordcraft_engine::io::save_bytes("image.docx", &s.doc).unwrap();
    let reopened = wordcraft_engine::io::open_bytes("image.docx", &bytes).unwrap();
    let p = reopened
        .para_paths(StoryRef::Body)
        .into_iter()
        .find_map(|path| {
            let para = reopened.para(StoryRef::Body, &path)?;
            para.text.char_indices().find_map(|(off, _)| {
                para.object_at(off)
                    .filter(|o| matches!(o, InlineObject::Image { .. }))
                    .cloned()
            })
        })
        .unwrap();
    let InlineObject::Image {
        alt, float, crop, ..
    } = p
    else {
        panic!("image")
    };
    assert_eq!(alt, "A blue rectangle");
    assert!(float.alt.decorative);
    assert_eq!(float.rot, 90.);
    assert!((crop[0] - 0.1).abs() < 0.001 && (crop[2] - 0.15).abs() < 0.001);
    for _ in depth..s.undo_depth() {
        s.run("edit.undo", &json!({})).unwrap();
    }
    assert_eq!(s.doc, before);
}

fn image(doc: &Document) -> InlineObject {
    doc.para_paths(StoryRef::Body)
        .into_iter()
        .find_map(|path| {
            let para = doc.para(StoryRef::Body, &path)?;
            para.text.char_indices().find_map(|(off, _)| {
                para.object_at(off)
                    .filter(|o| matches!(o, InlineObject::Image { .. }))
                    .cloned()
            })
        })
        .unwrap()
}
#[test]
fn transparency_stays_editable_and_never_rewrites_the_picture() {
    let mut s = Session::new(Document::new());
    let data =
        wordcraft_engine::cmd::insert::base64_decode(include_str!("fixtures/picture.b64")).unwrap();
    pictures::insert_data(&mut s, &data).unwrap();
    s.run("arrange.rotate", &json!({"direction":"right"}))
        .unwrap();
    s.run("picture.crop", &json!({"left":0.1})).unwrap();
    pictures::placement(&mut s, Some("left"), 4.).unwrap();
    let before = s.doc.clone();
    let depth = s.undo_depth();
    pictures::transparency(&mut s, 35.).unwrap();
    assert_eq!(s.undo_depth(), depth + 1);
    assert_eq!(s.doc.media, before.media, "the original bytes are kept");
    assert_eq!(pictures::transparency_of(&image(&s.doc)), Some(35.));
    // Everything except the transparency is as it was.
    let mut expected = image(&before);
    if let InlineObject::Image { fx, .. } = &mut expected {
        fx.transparency = 35_000;
    }
    assert_eq!(image(&s.doc), expected);

    let bytes = wordcraft_engine::io::save_bytes("image.docx", &s.doc).unwrap();
    let mut reopened =
        Session::new(wordcraft_engine::io::open_bytes("image.docx", &bytes).unwrap());
    assert_eq!(pictures::transparency_of(&image(&reopened.doc)), Some(35.));
    assert!(
        reopened
            .doc
            .media
            .values()
            .any(|m| m.as_slice() == data.as_slice())
    );
    // A reopened picture can go back to fully opaque.
    let path = reopened.doc.para_paths(StoryRef::Body)[0].clone();
    let off = reopened
        .doc
        .para(StoryRef::Body, &path)
        .unwrap()
        .text
        .find(wordcraft_doc::para::OBJ)
        .unwrap();
    let pos = wordcraft_doc::Pos {
        story: StoryRef::Body,
        path,
        off,
    };
    pictures::select(&mut reopened, &pos).unwrap();
    pictures::transparency(&mut reopened, 0.).unwrap();
    assert_eq!(pictures::transparency_of(&image(&reopened.doc)), Some(0.));

    assert!(
        wordcraft_gnome::saving::format_preservation_error(&s, std::path::Path::new("a.odt"))
            .is_some(),
        "ODT cannot keep it, so saving there must not drop it silently"
    );
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
}
#[test]
fn transparency_rejects_invalid_values_and_missing_images() {
    let mut s = Session::new(Document::new());
    assert!(pictures::transparency(&mut s, 50.).is_err());
    let data =
        wordcraft_engine::cmd::insert::base64_decode(include_str!("fixtures/picture.b64")).unwrap();
    pictures::insert_data(&mut s, &data).unwrap();
    let before = s.doc.clone();
    for value in [-1., 100.5, f64::NAN] {
        assert!(pictures::transparency(&mut s, value).is_err());
    }
    assert_eq!(s.doc, before);
}

#[test]
fn borders_are_drawn_separately_and_round_trip_docx() {
    use wordcraft_doc::props::Rgb;
    let mut s = Session::new(Document::new());
    assert!(pictures::border(&mut s, &json!({"style":"solid"})).is_err());
    let data =
        wordcraft_engine::cmd::insert::base64_decode(include_str!("fixtures/picture.b64")).unwrap();
    pictures::insert_data(&mut s, &data).unwrap();
    pictures::transparency(&mut s, 20.).unwrap();
    let before = s.doc.clone();
    let depth = s.undo_depth();
    pictures::border(&mut s, &json!({"color":"C00000"})).unwrap();
    assert_eq!(s.undo_depth(), depth + 1);
    pictures::border(&mut s, &json!({"width":3.0})).unwrap();
    for style in ["dashed", "dotted", "solid", "double"] {
        pictures::border(&mut s, &json!({"style":style})).unwrap();
        let outline = pictures::outline_of(&image(&s.doc)).unwrap();
        assert_eq!(pictures::border_style(Some(&outline)), style);
        assert_eq!((outline.color, outline.points()), (Rgb(0xC0, 0, 0), 3.));
        let bytes = wordcraft_engine::io::save_bytes("image.docx", &s.doc).unwrap();
        let reopened = wordcraft_engine::io::open_bytes("image.docx", &bytes).unwrap();
        assert_eq!(pictures::outline_of(&image(&reopened)), Some(outline));
        assert_eq!(pictures::transparency_of(&image(&reopened)), Some(20.));
    }
    assert_eq!(s.doc.media, before.media, "the picture itself is untouched");
    assert_eq!(pictures::layout(&s).unwrap().effect, [1.5; 4]);
    assert!(
        wordcraft_gnome::saving::format_preservation_error(&s, std::path::Path::new("a.odt"))
            .is_some()
    );
    let valid = s.doc.clone();
    for bad in [
        json!({"width":0}),
        json!({"width":1000}),
        json!({"color":"red?"}),
        json!({"style":"wavy"}),
    ] {
        assert!(pictures::border(&mut s, &bad).is_err());
    }
    assert_eq!(s.doc, valid);
    pictures::border(&mut s, &json!({"style":"none"})).unwrap();
    assert_eq!(pictures::outline_of(&image(&s.doc)), None);
    assert_eq!(pictures::layout(&s).unwrap().effect, [0.; 4]);
    for _ in depth..s.undo_depth() {
        s.run("edit.undo", &json!({})).unwrap();
    }
    assert_eq!(s.doc, before);
}
#[test]
fn room_reserved_for_other_effects_survives_a_border() {
    let mut s = Session::new(Document::new());
    let data =
        wordcraft_engine::cmd::insert::base64_decode(include_str!("fixtures/picture.b64")).unwrap();
    pictures::insert_data(&mut s, &data).unwrap();
    let pos = pictures::selected(&s).unwrap().0;
    let para = s.doc.para_mut(pos.story, &pos.path).unwrap();
    let Some(InlineObject::Image { float, .. }) = para.object_at_mut(pos.off) else {
        panic!("image")
    };
    float.effect = [0., 0., 20., 20.];
    pictures::border(&mut s, &json!({"width":4.0})).unwrap();
    assert_eq!(pictures::layout(&s).unwrap().effect, [2., 2., 20., 20.]);
    pictures::border(&mut s, &json!({"style":"none"})).unwrap();
    assert_eq!(pictures::layout(&s).unwrap().effect, [0., 0., 20., 20.]);
}
/// Synthetic file: a theme-colored triple dashed line, an explicit absence of line, and none.
#[test]
fn imported_borders_keep_their_exact_line_until_its_style_changes() {
    use wordcraft_doc::picfx::{CompoundLine, OutlineDash};
    let mut s = Session::new(
        wordcraft_engine::io::open_bytes("a.docx", include_bytes!("fixtures/image-borders.docx"))
            .unwrap(),
    );
    let objects = |s: &Session| {
        s.doc
            .para_paths(StoryRef::Body)
            .into_iter()
            .filter_map(|path| {
                let object = s.doc.para(StoryRef::Body, &path)?.object_at(0)?.clone();
                Some((path, object))
            })
            .collect::<Vec<_>>()
    };
    let found = objects(&s);
    assert_eq!(found.len(), 3);
    assert_eq!(pictures::outline_of(&found[1].1), None);
    assert_eq!(pictures::outline_of(&found[2].1), None);
    let read = pictures::outline_of(&found[0].1).unwrap();
    assert_eq!(read.points(), 3.);
    assert_eq!(
        (read.dash, read.compound),
        (OutlineDash::LongDashDot, CompoundLine::Triple)
    );
    assert_ne!(read.color, wordcraft_doc::props::Rgb::BLACK);
    let pos = wordcraft_doc::Pos {
        story: StoryRef::Body,
        path: found[0].0.clone(),
        off: 0,
    };
    pictures::select(&mut s, &pos).unwrap();
    pictures::border(&mut s, &json!({"width":2.0})).unwrap();
    let changed = pictures::outline_of(&objects(&s)[0].1).unwrap();
    assert_eq!(
        (changed.color, changed.dash, changed.compound),
        (read.color, read.dash, read.compound)
    );
    let bytes = wordcraft_engine::io::save_bytes("a.docx", &s.doc).unwrap();
    s.doc = wordcraft_engine::io::open_bytes("a.docx", &bytes).unwrap();
    assert_eq!(pictures::outline_of(&objects(&s)[0].1), Some(changed));
}
