//! Page color, page border, watermark, drop caps, brightness and contrast, and lighter pictures.
use serde_json::json;
use std::path::PathBuf;
use wordcraft_doc::{Document, StoryRef, para::InlineObject};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    open_document,
    page_background::{self, Background, PageBorder},
    pictures::{self, Tone},
    saving,
};

fn round_trip(s: &mut Session, extension: &str) -> Result<Session, String> {
    let path: PathBuf = std::env::temp_dir().join(format!(
        "leaf-design-{}-{:?}.{extension}",
        std::process::id(),
        std::thread::current().id()
    ));
    let result = saving::save(s, &path).and_then(|_| open_document(&path));
    let _ = std::fs::remove_file(path);
    result
}
fn picture() -> Vec<u8> {
    wordcraft_engine::cmd::insert::base64_decode(include_str!("fixtures/picture.b64")).unwrap()
}
fn image(s: &Session) -> InlineObject {
    let paths = s.doc.para_paths(StoryRef::Body).into_iter();
    paths
        .flat_map(|path| s.doc.para(StoryRef::Body, &path).unwrap().objects.clone())
        .find(|o| matches!(o, InlineObject::Image { .. }))
        .unwrap()
}

#[test]
fn the_page_background_is_one_undo_step_and_survives_docx() {
    let mut s = Session::new(Document::from_text("text"));
    let plain = page_background::current(&s);
    assert_eq!(plain.color, None);
    assert_eq!(plain.watermark, "");
    let new = Background {
        color: Some("FFF7E0".into()),
        border: None,
        watermark: " BORRADOR ".into(),
        diagonal: false,
    };
    assert_eq!(page_background::apply(&mut s, &new), Ok(true));
    let set = page_background::current(&s);
    assert_eq!(set.watermark, "BORRADOR");
    assert_eq!(set.color.as_deref(), Some("FFF7E0"));
    assert_eq!(page_background::apply(&mut s, &set), Ok(false));
    let reopened = round_trip(&mut s, "docx").unwrap();
    assert_eq!(page_background::current(&reopened), set);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(page_background::current(&s), plain);
}

fn border(style: &str, color: Option<&str>, width: f32) -> PageBorder {
    PageBorder {
        style: style.into(),
        color: color.map(str::to_owned),
        width,
    }
}

#[test]
fn a_page_border_goes_round_every_page_and_survives_docx_and_odt() {
    let mut s = Session::new(Document::from_text("one\ntwo"));
    s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
    assert_eq!(s.doc.sections().len(), 2);
    let plain = page_background::current(&s);
    assert_eq!(plain.border, None);
    let new = Background {
        border: Some(border("double", Some("C01C28"), 1.5)),
        ..plain.clone()
    };
    assert_eq!(page_background::apply(&mut s, &new), Ok(true));
    assert_eq!(page_background::apply(&mut s, &new), Ok(false));
    let boxed = |s: &Session| {
        s.doc
            .sections()
            .iter()
            .filter(|(_, section)| section.page_borders.is_some_and(|b| b.any_visible()))
            .count()
    };
    assert_eq!(boxed(&s), 2);
    for extension in ["docx", "odt"] {
        let reopened = round_trip(&mut s, extension).unwrap();
        assert_eq!(page_background::current(&reopened), new, "{extension}");
        assert_eq!(boxed(&reopened), 2, "{extension}");
    }
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(page_background::current(&s), plain);
    s.run("edit.redo", &json!({})).unwrap();
    assert_eq!(page_background::apply(&mut s, &plain), Ok(true));
    assert_eq!(boxed(&s), 0);
}

#[test]
fn changing_a_page_border_keeps_where_the_file_has_it() {
    use wordcraft_doc::section::{PageBorderPages, PageBorderPlace};
    let mut s = Session::new(Document::from_text("one\ntwo"));
    s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
    // Only the cover has it, without its right side, measured from the text.
    let first = s.doc.sections()[0].0;
    let place = PageBorderPlace {
        from_text: true,
        pages: PageBorderPages::First,
        shadow: true,
        behind: false,
    };
    s.run(
        "design.pageBorders",
        &json!({"applyTo": "document", "sides": {
            "top": {"style": "dotted", "width": 2, "color": "112233"},
            "left": {"style": "single", "width": 1, "color": "112233"},
            "bottom": {"style": "dotted", "width": 2, "color": "112233"},
            "right": null,
        }}),
    )
    .unwrap();
    s.doc.section_mut(first).page_border_place = place;
    let last = s.doc.sections()[1].0;
    s.doc.section_mut(last).page_borders = None;
    let old = page_background::current(&s);
    assert_eq!(old.border, Some(border("dotted", Some("112233"), 2.)));
    let before = s.doc.sections()[0].1.page_borders.unwrap();
    let new = Background {
        border: Some(border("dotted", Some("00FF00"), 2.)),
        ..old
    };
    assert_eq!(page_background::apply(&mut s, &new), Ok(true));
    let sections = s.doc.sections();
    let after = sections[0].1.page_borders.unwrap();
    assert_eq!(after.right, before.right);
    for (after, before) in [(after.top, before.top), (after.left, before.left)] {
        let (after, before) = (after.unwrap(), before.unwrap());
        assert_eq!(after.color.unwrap().hex(), "00FF00");
        assert_eq!(
            (after.style, after.width, after.space),
            (before.style, before.width, before.space)
        );
    }
    assert_eq!(sections[0].1.page_border_place, place);
    assert_eq!(sections[1].1.page_borders, None);
}

#[test]
fn odt_keeps_the_background_or_is_refused() {
    let mut s = Session::new(Document::from_text("text"));
    let new = Background {
        color: Some("FFF7E0".into()),
        border: None,
        watermark: "DRAFT".into(),
        diagonal: true,
    };
    page_background::apply(&mut s, &new).unwrap();
    match round_trip(&mut s, "odt") {
        Ok(reopened) => assert_eq!(page_background::current(&reopened), new),
        Err(error) => assert!(error.contains("DOCX"), "{error}"),
    }
}

#[test]
fn drop_caps_are_added_moved_and_removed() {
    let mut s = Session::new(Document::from_text("Once upon a time"));
    let lines = |s: &Session| {
        let path = &s.doc.para_paths(StoryRef::Body)[0];
        let props = &s.doc.para(StoryRef::Body, path).unwrap().props;
        (props.drop_cap, props.drop_cap_margin == Some(true))
    };
    page_background::drop_cap(&mut s, "dropped").unwrap();
    assert_eq!(lines(&s), (Some(3), false));
    page_background::drop_cap(&mut s, "margin").unwrap();
    assert_eq!(lines(&s), (Some(3), true));
    let reopened = round_trip(&mut s, "docx").unwrap();
    assert_eq!(lines(&reopened), (Some(3), true));
    match round_trip(&mut s, "odt") {
        Ok(reopened) => assert_eq!(lines(&reopened).0, Some(3)),
        Err(error) => assert!(error.contains("DOCX"), "{error}"),
    }
    page_background::drop_cap(&mut s, "none").unwrap();
    assert_eq!(lines(&s).0, None);
    let mut empty = Session::new(Document::new());
    assert!(page_background::drop_cap(&mut empty, "dropped").is_err());
}

#[test]
fn brightness_and_contrast_stay_editable() {
    let mut s = Session::new(Document::new());
    pictures::insert_data(&mut s, &picture()).unwrap();
    let media = s.doc.media.clone();
    pictures::set_tone(&mut s, Tone::Brightness, 30.).unwrap();
    pictures::set_tone(&mut s, Tone::Contrast, -20.).unwrap();
    pictures::set_tone(&mut s, Tone::Transparency, 10.).unwrap();
    assert!(pictures::set_tone(&mut s, Tone::Contrast, 101.).is_err());
    assert!(pictures::set_tone(&mut s, Tone::Transparency, -1.).is_err());
    assert_eq!(s.doc.media, media, "the pixels are not touched");
    let reopened = round_trip(&mut s, "docx").unwrap();
    let values = Tone::ALL.map(|tone| pictures::tone_of(&image(&reopened), tone));
    assert_eq!(values, [Some(30.), Some(-20.), Some(10.)]);
}

#[test]
fn only_pictures_with_spare_detail_are_exchanged_and_undo_restores_them() {
    let mut s = Session::new(Document::new());
    pictures::insert_data(&mut s, &picture()).unwrap();
    assert!(pictures::oversized(&s).is_empty());
    let (_, w, h) = pictures::selected(&s).unwrap();
    pictures::resize(&mut s, w / 20., h / 20., true, true).unwrap();
    let found = pictures::oversized(&s);
    assert_eq!(found.len(), 1);
    assert!(found[0].1 < 0.8, "{found:?}");
    let before = image(&s);
    let other = b"\x89PNG other".to_vec();
    pictures::exchange_files(&mut s, vec![(found[0].0.clone(), other.clone(), "png")]).unwrap();
    let InlineObject::Image { media, w, .. } = image(&s) else {
        unreachable!()
    };
    assert_eq!(*s.doc.media[&media], other);
    assert!(matches!(&before, InlineObject::Image { w: old, .. } if *old == w));
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(image(&s), before);
}
