use serde_json::json;
use wordcraft_doc::{Document, StoryRef, para::InlineObject};
use wordcraft_engine::Session;
use wordcraft_gnome::pictures::{self, Tone};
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
    pictures::arrange(
        &mut s,
        &json!({"wrap":"square","align":"left","distance":4.0}),
    )
    .unwrap();
    let before = s.doc.clone();
    let depth = s.undo_depth();
    pictures::set_tone(&mut s, Tone::Transparency, 35.).unwrap();
    assert_eq!(s.undo_depth(), depth + 1);
    assert_eq!(s.doc.media, before.media, "the original bytes are kept");
    assert_eq!(
        pictures::tone_of(&image(&s.doc), Tone::Transparency),
        Some(35.)
    );
    // Everything except the transparency is as it was.
    let mut expected = image(&before);
    if let InlineObject::Image { fx, .. } = &mut expected {
        fx.transparency = 35_000;
    }
    assert_eq!(image(&s.doc), expected);

    let bytes = wordcraft_engine::io::save_bytes("image.docx", &s.doc).unwrap();
    let mut reopened =
        Session::new(wordcraft_engine::io::open_bytes("image.docx", &bytes).unwrap());
    assert_eq!(
        pictures::tone_of(&image(&reopened.doc), Tone::Transparency),
        Some(35.)
    );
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
    pictures::set_tone(&mut reopened, Tone::Transparency, 0.).unwrap();
    assert_eq!(
        pictures::tone_of(&image(&reopened.doc), Tone::Transparency),
        Some(0.)
    );

    let bytes = wordcraft_engine::io::save_bytes("copy.odt", &s.doc).unwrap();
    let odt = wordcraft_engine::io::open_bytes("copy.odt", &bytes).unwrap();
    assert_eq!(odt, s.doc, "what ODF cannot say goes beside it");
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
}
#[test]
fn transparency_rejects_invalid_values_and_missing_images() {
    let mut s = Session::new(Document::new());
    assert!(pictures::set_tone(&mut s, Tone::Transparency, 50.).is_err());
    let data =
        wordcraft_engine::cmd::insert::base64_decode(include_str!("fixtures/picture.b64")).unwrap();
    pictures::insert_data(&mut s, &data).unwrap();
    let before = s.doc.clone();
    for value in [-1., 100.5, f64::NAN] {
        assert!(pictures::set_tone(&mut s, Tone::Transparency, value).is_err());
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
    pictures::set_tone(&mut s, Tone::Transparency, 20.).unwrap();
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
        assert_eq!(
            pictures::tone_of(&image(&reopened), Tone::Transparency),
            Some(20.)
        );
    }
    assert_eq!(s.doc.media, before.media, "the picture itself is untouched");
    assert_eq!(pictures::layout(&s).unwrap().effect, [1.5; 4]);
    let bytes = wordcraft_engine::io::save_bytes("copy.odt", &s.doc).unwrap();
    let odt = wordcraft_engine::io::open_bytes("copy.odt", &bytes).unwrap();
    assert_eq!(odt, s.doc);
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

fn fixture_data(text: &str) -> Vec<u8> {
    wordcraft_engine::cmd::insert::base64_decode(text).unwrap()
}

fn reopen(name: &str, doc: &Document) -> Document {
    let bytes = wordcraft_engine::io::save_bytes(name, doc).unwrap();
    wordcraft_engine::io::open_bytes(name, &bytes).unwrap()
}

#[test]
fn replacement_keeps_the_object_and_follows_the_chosen_size() {
    let dir = std::env::temp_dir().join(format!("leaf-replace-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // 20 by 50 pixels, in place of an image twice as wide as tall.
    let path = dir.join("tall.png");
    std::fs::write(
        &path,
        fixture_data(include_str!("fixtures/picture-tall.b64")),
    )
    .unwrap();
    let mut s = Session::new(Document::from_text(&"Text beside the image. ".repeat(60)));
    pictures::insert_data(&mut s, &fixture_data(include_str!("fixtures/picture.b64"))).unwrap();
    pictures::resize(&mut s, 100., 50., false, true).unwrap();
    pictures::arrange(
        &mut s,
        &json!({"wrap":"square","align":"right","distance":7}),
    )
    .unwrap();
    s.run("object.altText", &json!({"text":"A chart"})).unwrap();
    pictures::set_tone(&mut s, Tone::Transparency, 25.).unwrap();
    s.run("picture.crop", &json!({"left":0.1})).unwrap();
    pictures::resize(&mut s, 100., 50., false, true).unwrap();
    assert!(pictures::replacement_changes_shape(&s, (20, 50)));
    assert!(!pictures::replacement_changes_shape(&s, (400, 200)));
    let before = s.doc.clone();
    let float = pictures::layout(&s).unwrap();
    for (fit, size, crop) in [
        ("width", (100., 250.), [0.; 4]),
        ("frame", (20., 50.), [0.; 4]),
        ("fill", (100., 50.), [0., 0.4, 0., 0.4]),
        // 20 by 50 pixels at 96 per inch.
        ("original", (15., 37.5), [0.; 4]),
    ] {
        let depth = s.undo_depth();
        pictures::replace(&mut s, &path, fit).unwrap();
        assert_eq!(s.undo_depth(), depth + 1, "{fit}: one undo step");
        let InlineObject::Image {
            w,
            h,
            crop: found,
            alt,
            fx,
            float: kept,
            ..
        } = image(&s.doc)
        else {
            panic!("image")
        };
        assert!(
            (w - size.0).abs() < 0.1 && (h - size.1).abs() < 0.1,
            "{fit}: {w} by {h}"
        );
        for (a, b) in found.iter().zip(crop) {
            assert!((a - b).abs() < 0.001, "{fit}: {found:?}");
        }
        assert_eq!(kept, float, "{fit}: placement and spacing stay");
        assert_eq!(alt, "A chart");
        assert_eq!(fx.transparency, 25_000);
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!(s.doc, before, "{fit}: undo restores the original image");
    }
    let depth = s.undo_depth();
    std::fs::write(&path, b"not an image").unwrap();
    for fit in pictures::FITS {
        assert!(pictures::replace(&mut s, &path, fit).is_err());
    }
    assert_eq!(s.doc, before, "a failed replacement leaves the image");
    assert_eq!(s.undo_depth(), depth);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn wrapping_and_position_change_separately_and_round_trip() {
    let mut s = Session::new(Document::from_text(&"Text beside the image. ".repeat(60)));
    pictures::insert_data(&mut s, &fixture_data(include_str!("fixtures/picture.b64"))).unwrap();
    assert_eq!(
        pictures::wrap_name(&pictures::layout(&s).unwrap()),
        Some("inline")
    );
    assert_eq!(pictures::alignment(&pictures::layout(&s).unwrap()), None);
    assert!(
        pictures::arrange(&mut s, &json!({"align":"center"})).is_err(),
        "an image in the text has no position of its own"
    );
    for wrap in pictures::WRAPS.into_iter().filter(|w| *w != "inline") {
        for align in pictures::ALIGNMENTS {
            let depth = s.undo_depth();
            pictures::arrange(&mut s, &json!({"wrap":wrap})).unwrap();
            pictures::arrange(&mut s, &json!({"align":align})).unwrap();
            assert!(s.undo_depth() <= depth + 2);
            let pos = pictures::selected(&s).unwrap().0;
            let rect = s.layout().object(&pos, 0).unwrap().rect;
            let section = s.doc.sections()[0].1.clone();
            let room = section.text_width() - rect.w;
            let expected = section.margin_left
                + match align {
                    "left" => 0.,
                    "center" => room / 2.,
                    _ => room,
                };
            assert!(
                (rect.x - expected).abs() < 0.5,
                "{wrap} {align}: {} instead of {expected}",
                rect.x
            );
            for name in ["image.docx", "image.odt"] {
                let InlineObject::Image { float, .. } = image(&reopen(name, &s.doc)) else {
                    panic!("image")
                };
                assert_eq!(pictures::wrap_name(&float), Some(wrap), "{name} {align}");
                assert_eq!(pictures::alignment(&float), Some(align), "{name} {wrap}");
            }
        }
    }
}

#[test]
fn imported_placement_survives_until_its_own_control_is_used() {
    use wordcraft_doc::para::{Anchor, Wrap};
    let mut s = Session::new(Document::from_text(&"Text beside the image. ".repeat(60)));
    pictures::insert_data(&mut s, &fixture_data(include_str!("fixtures/picture.b64"))).unwrap();
    let (pos, _, _) = pictures::selected(&s).unwrap();
    let Some(InlineObject::Image { float, .. }) = s
        .doc
        .para_mut(pos.story, &pos.path)
        .unwrap()
        .object_at_mut(pos.off)
    else {
        panic!("image")
    };
    float.wrap = Wrap::Tight;
    (float.h_rel, float.v_rel) = (Anchor::Page, Anchor::Page);
    (float.x, float.y) = (90., 120.);
    (float.dist, float.dist_top, float.dist_bottom) = (9., 2., 3.);
    let float = float.clone();
    assert_eq!(pictures::wrap_name(&float), None);
    assert_eq!(pictures::alignment(&float), None);
    // Wrapping leaves the position and the unequal distances alone.
    pictures::arrange(&mut s, &json!({"wrap":"square"})).unwrap();
    let wrapped = pictures::layout(&s).unwrap();
    assert_eq!(
        wrapped,
        wordcraft_doc::para::Float {
            wrap: Wrap::Square,
            ..float
        }
    );
    // Alignment leaves the wrapping, the height and the distances alone.
    pictures::arrange(&mut s, &json!({"align":"center"})).unwrap();
    let aligned = pictures::layout(&s).unwrap();
    assert_eq!(aligned.wrap, Wrap::Square);
    assert_eq!((aligned.v_rel, aligned.y), (Anchor::Page, 120.));
    assert_eq!(
        (aligned.dist, aligned.dist_top, aligned.dist_bottom),
        (9., 2., 3.)
    );
    pictures::arrange(&mut s, &json!({"distance":5})).unwrap();
    let spaced = pictures::layout(&s).unwrap();
    assert_eq!(
        (spaced.dist, spaced.dist_top, spaced.dist_bottom),
        (5., 5., 5.)
    );
    assert_eq!(pictures::alignment(&spaced), Some("center"));
}

#[test]
fn the_alignment_buttons_move_a_floating_picture() {
    use wordcraft_gnome::{formatting, shading_padding};
    let mut s = Session::new(Document::new());
    let data =
        wordcraft_engine::cmd::insert::base64_decode(include_str!("fixtures/picture.b64")).unwrap();
    pictures::insert_data(&mut s, &data).unwrap();
    // In the text, its paragraph moves it.
    assert!(pictures::align_floating(&mut s, "center").is_none());
    pictures::arrange(&mut s, &json!({"wrap":"square"})).unwrap();
    let position = |s: &Session| pictures::alignment(&pictures::layout(s).unwrap());
    let paragraph = |s: &Session| {
        let p = s.doc.para_at(&s.sel.focus).unwrap();
        s.doc.styles.resolve_para(&p.props).align
    };
    let before = paragraph(&s);
    shading_padding::format(&mut s, "para.align", &json!({"value":"center"})).unwrap();
    assert_eq!(position(&s), Some("center"));
    formatting::apply(&mut s, formatting::Format::AlignRight).unwrap();
    assert_eq!(position(&s), Some("right"));
    assert_eq!(paragraph(&s), before, "its paragraph stays as it was");
    s.undo();
    assert_eq!(position(&s), Some("center"), "each change is one step");
}
