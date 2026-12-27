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
