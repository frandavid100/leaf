//! Word's usual fonts that no installed font measures like: their substitutes take their room.
use serde_json::json;
use wordcraft_doc::{Document, Pos, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::selection::set_caret;

const TEXT: &str = "the quick brown fox jumps over the lazy dog and rests";

/// The width per character of `TEXT` in `font`, in em.
fn width(font: &str) -> f32 {
    let mut s = Session::new(Document::new());
    s.run("format.font", &json!({"name": font})).unwrap();
    s.run("format.size", &json!({"size": 10})).unwrap();
    s.run("text.insert", &json!({"text": TEXT})).unwrap();
    set_caret(&mut s, &Pos::body(0, 0), false).unwrap();
    let start = s.layout().caret(&Pos::body(0, 0)).unwrap();
    let end = s.doc.end_of(StoryRef::Body);
    let end = s.layout().caret(&end).unwrap();
    (end.x - start.x) / TEXT.len() as f32 / 10.0
}

#[test]
fn missing_fonts_differ_as_the_real_ones_do() {
    // Measured from public PDF files made with each font. They hold with the font installed too.
    for (font, expected) in [
        ("Verdana", 0.51),
        ("Century Gothic", 0.49),
        ("Tahoma", 0.45),
        ("Gill Sans MT", 0.41),
        ("Arial Narrow", 0.36),
    ] {
        let measured = width(font);
        assert!((measured - expected).abs() < 0.05, "{font}: {measured}");
    }
}
