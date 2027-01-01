//! The shapes that can be drawn and changed into one another, with Word's own geometry.
use serde_json::json;
use std::sync::Arc;
use wordcraft_doc::{freeform::Freeform, para::InlineObject, para::ShapeKind};
use wordcraft_engine::{Session, cmd::objects};

/// Leaf's name of each shape, the number Word gives it ([MS-ODRAW] MSOSPT) and its DrawingML name.
const KINDS: [(&str, u32, &str); 17] = [
    ("rectangle", 1, "rect"),
    ("rounded", 2, "roundRect"),
    ("ellipse", 3, "ellipse"),
    ("triangle", 5, "triangle"),
    ("right-triangle", 6, "rtTriangle"),
    ("diamond", 4, "diamond"),
    ("parallelogram", 7, "parallelogram"),
    ("pentagon", 56, "pentagon"),
    ("hexagon", 9, "hexagon"),
    ("star", 12, "star5"),
    ("cross", 11, "plus"),
    ("heart", 74, "heart"),
    ("cylinder", 22, "can"),
    ("block", 13, "rightArrow"),
    ("double-block", 69, "leftRightArrow"),
    ("speech", 62, "wedgeRoundRectCallout"),
    ("thought", 106, "cloudCallout"),
];

/// The names [`change`] takes, in the order they are offered.
pub fn names() -> impl Iterator<Item = &'static str> {
    KINDS.iter().map(|(name, ..)| *name)
}

/// Which of [`names`] a shape is: `None` for lines and for any other shape a file has.
pub fn of(object: &InlineObject) -> Option<&'static str> {
    let InlineObject::Shape { kind, extra, .. } = object else {
        return None;
    };
    let named = |wanted: &str| {
        KINDS
            .iter()
            .find(|(.., preset)| *preset == wanted)
            .map(|(name, ..)| *name)
    };
    if let Some(preset) = &extra.preset {
        let name = preset.split_once("prst=\"")?.1.split_once('"')?.0;
        return named(name);
    }
    named(match kind {
        ShapeKind::Rectangle | ShapeKind::TextBox => "rect",
        ShapeKind::RoundedRectangle => "roundRect",
        ShapeKind::Ellipse => "ellipse",
        ShapeKind::Triangle => "triangle",
        ShapeKind::RightTriangle => "rtTriangle",
        ShapeKind::Diamond => "diamond",
        ShapeKind::Star => "star5",
        ShapeKind::Heart => "heart",
        ShapeKind::Arrow => "rightArrow",
        _ => return None,
    })
}

/// Make the selected shape, or the text box with the caret, another of [`names`]. Its size,
/// colors, place and text stay.
pub fn change(s: &mut Session, name: &str) -> Result<(), String> {
    let (_, number, _) = KINDS
        .iter()
        .find(|(known, ..)| *known == name)
        .ok_or_else(|| format!("Unknown shape {name}"))?;
    let (pos, object) =
        objects::selected_or_text_box(s).ok_or(crate::t!("Select a shape or a text box"))?;
    let InlineObject::Shape {
        kind, w, h, story, ..
    } = object
    else {
        return Err(crate::t!("Select a shape or a text box").into());
    };
    if kind.is_open() {
        return Err(crate::t!("Select a shape or a text box").into());
    }
    let painted = craft_docx::Painted {
        outline: true,
        fill: true,
    };
    let look = craft_docx::mso_shape(*number, [None; 2], w, h, painted);
    let own = match look.own {
        Some((geometry, preset)) => {
            // The same type in the two models, which only differ in where they are kept.
            let geometry: Freeform = serde_json::to_value(&*geometry)
                .and_then(serde_json::from_value)
                .map_err(|e| e.to_string())?;
            Some((Arc::new(geometry), preset))
        }
        None => None,
    };
    let kind = match (&own, name) {
        (Some(_), _) => ShapeKind::Freeform,
        (None, "rectangle") if story.is_some() => ShapeKind::TextBox,
        (None, "rectangle") => ShapeKind::Rectangle,
        (None, "rounded") => ShapeKind::RoundedRectangle,
        (None, "ellipse") => ShapeKind::Ellipse,
        (None, "triangle") => ShapeKind::Triangle,
        (None, "right-triangle") => ShapeKind::RightTriangle,
        (None, "diamond") => ShapeKind::Diamond,
        (None, "star") => ShapeKind::Star,
        (None, "heart") => ShapeKind::Heart,
        (None, "block") => ShapeKind::Arrow,
        _ => return Err(format!("No geometry for {name}")),
    };
    crate::operations::atomic(s, crate::t!("Change Shape"), |s| {
        s.run("shape.change", &json!({"kind": kind}))
            .map_err(|e| e.to_string())?;
        let paragraph = s
            .doc
            .para_mut(pos.story, &pos.path)
            .map_err(|e| e.to_string())?;
        if let Some(InlineObject::Shape {
            freeform, extra, ..
        }) = paragraph.object_at_mut(pos.off)
        {
            extra.corner = None;
            (*freeform, extra.preset) = own.unzip();
        }
        paragraph.touch();
        // Where the text goes in a shape that is not a rectangle.
        if let Some(part) = story.and_then(|id| s.doc.parts.get_mut(&id)) {
            part.body.area = look.area;
        }
        Ok(())
    })
}
