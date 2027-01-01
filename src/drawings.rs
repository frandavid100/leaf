//! Shapes and text boxes, and what they share with pictures: selecting, moving and resizing.
use serde_json::json;
use wordcraft_doc::{
    Pos,
    para::{InlineObject, OBJ, Wrap},
    props::Rgb,
};
use wordcraft_engine::{Session, cmd::objects, layout::DocLayout};

/// The shapes that can be drawn: the name used in actions, and the engine's kind and options.
pub const SHAPES: [&str; 5] = ["speech", "arrow", "line", "rectangle", "ellipse"];

/// The rest, a step further. Right triangles and the like are in [`crate::shape_kinds`] only.
pub const MORE_SHAPES: [&str; 12] = [
    "rounded",
    "triangle",
    "diamond",
    "pentagon",
    "hexagon",
    "star",
    "cross",
    "heart",
    "cylinder",
    "block",
    "double-arrow",
    "thought",
];

/// How near its border a text box is grabbed instead of its text, in points.
pub const BORDER: f32 = 4.;

fn failed(error: impl ToString) -> String {
    error.to_string()
}
fn nothing() -> String {
    crate::t!("Select a shape or a text box").into()
}

/// The selected picture or shape. As before, a picture is also the one beside the caret.
pub fn selected(s: &Session) -> Option<(Pos, InlineObject)> {
    if let Some((pos, _, _)) = crate::pictures::selected(s) {
        let object = s.doc.para_at(&pos)?.object_at(pos.off)?.clone();
        return Some((pos, object));
    }
    shape(s).map(|(pos, object)| (pos, object.clone()))
}

/// The selected shape or text box, when it is the whole selection.
pub fn shape(s: &Session) -> Option<(Pos, &InlineObject)> {
    objects::object_selection(s).filter(|(_, o)| matches!(o, InlineObject::Shape { .. }))
}

/// Whether its inside is text, so only its border grabs it.
pub fn has_text(object: &InlineObject) -> bool {
    matches!(object, InlineObject::Shape { story: Some(_), .. })
}

pub fn is_inline(object: &InlineObject) -> bool {
    object
        .frame()
        .is_some_and(|(_, _, float)| float.wrap == Wrap::Inline)
}

/// The picture, shape or text box border at a point of the page.
pub fn at(
    s: &Session,
    layout: &DocLayout,
    page: usize,
    (x, y): (f32, f32),
    edge: f32,
) -> Option<Pos> {
    let story = layout
        .header_footer_at(page, y)
        .map(|(story, _)| story)
        .unwrap_or(wordcraft_doc::StoryRef::Body);
    let object = |pos: &Pos| s.doc.para_at(pos).and_then(|p| p.object_at(pos.off));
    // Exactly on it first: a border nearby must not hide what is really under the pointer.
    for reach in [0., edge] {
        let Some(hit) = layout.object_at_in(page, x, y, reach, story) else {
            continue;
        };
        match object(&hit.pos()) {
            Some(InlineObject::Image { .. }) if reach == 0. => return Some(hit.pos()),
            Some(InlineObject::Shape { .. }) => return Some(hit.pos()),
            _ => {}
        }
    }
    None
}

pub fn select(s: &mut Session, pos: &Pos) -> Result<(), String> {
    if !matches!(
        s.doc.para_at(pos).and_then(|p| p.object_at(pos.off)),
        Some(InlineObject::Image { .. } | InlineObject::Shape { .. })
    ) {
        return Err(nothing());
    }
    let end = Pos {
        off: pos.off + OBJ.len_utf8(),
        ..pos.clone()
    };
    crate::selection::select_range(s, pos, &end)
}

/// Drawing never replaces the selected text: the new object goes after it.
fn collapse(s: &mut Session) -> Result<(), String> {
    let (_, end) = s.sel.ordered();
    crate::selection::set_caret(s, &end, false)
}

/// Draw one of [`SHAPES`] or [`MORE_SHAPES`] at the caret and select it.
pub fn insert_shape(s: &mut Session, name: &str) -> Result<(), String> {
    // What is said is written inside it.
    if matches!(name, "speech" | "thought") {
        return crate::operations::atomic(s, crate::t!("Insert Shape"), |s| {
            insert_text_box(s)?;
            crate::shape_kinds::change(s, name)
        });
    }
    let (options, wrap) = match name {
        "arrow" => (
            json!({"kind": "straightConnector", "width": 144, "height": 0, "arrow": "end"}),
            "inFrontOfText",
        ),
        "double-arrow" => (
            json!({"kind": "straightConnector", "width": 144, "height": 0, "arrow": "both"}),
            "inFrontOfText",
        ),
        "line" => (
            json!({"kind": "straightConnector", "width": 144, "height": 0}),
            "inFrontOfText",
        ),
        "rectangle" => (json!({"kind": "rectangle"}), "square"),
        "rounded" => (json!({"kind": "roundedRectangle"}), "square"),
        "ellipse" => (json!({"kind": "ellipse"}), "square"),
        "block" => (json!({"kind": "arrow"}), "square"),
        _ if MORE_SHAPES.contains(&name) => {
            let width = if name == "cylinder" { 54 } else { 72 };
            (json!({"width": width, "height": 72}), "square")
        }
        _ => return Err(format!("Unknown shape {name}")),
    };
    // Those above are drawn as a rectangle that is then made another shape.
    let kind = options.get("kind").is_none().then_some(name);
    crate::operations::atomic(s, crate::t!("Insert Shape"), |s| {
        collapse(s)?;
        s.run("insert.shape", &options).map_err(failed)?;
        s.run("arrange.wrap", &json!({"wrap": wrap}))
            .map_err(failed)?;
        let (pos, _) = objects::selected(s).ok_or_else(nothing)?;
        select(s, &pos)?;
        kind.map_or(Ok(()), |kind| crate::shape_kinds::change(s, kind))
    })
}

/// Add a text box at the caret and leave the caret inside it.
pub fn insert_text_box(s: &mut Session) -> Result<(), String> {
    crate::operations::atomic(s, crate::t!("Insert Text Box"), |s| {
        collapse(s)?;
        s.run("insert.textBox", &json!({"width": 180, "height": 72}))
            .map_err(failed)?;
        s.run("arrange.wrap", &json!({"wrap": "square"}))
            .map_err(failed)?;
        Ok(())
    })
}

/// What a person can choose about a shape or a text box.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// RRGGBB, or `None` for no fill.
    pub fill: Option<String>,
    /// RRGGBB, or `None` for no outline.
    pub stroke: Option<String>,
    /// In points.
    pub stroke_width: f32,
    pub width: f32,
    pub height: f32,
    /// Clockwise, in degrees.
    pub rotation: f32,
    pub wrap: Wrap,
}

/// Lines have no inside to fill.
pub fn can_fill(s: &Session) -> bool {
    matches!(shape(s), Some((_, InlineObject::Shape { kind, .. })) if !kind.is_open())
}

pub fn look(s: &Session) -> Option<Look> {
    let (_, object) = shape(s)?;
    let InlineObject::Shape {
        w,
        h,
        fill,
        stroke,
        stroke_width,
        float,
        ..
    } = object
    else {
        return None;
    };
    Some(Look {
        fill: fill.as_ref().map(|fill| fill.main_color().hex()),
        stroke: stroke.map(Rgb::hex),
        stroke_width: *stroke_width,
        width: *w,
        height: *h,
        rotation: float.spin().deg,
        wrap: float.wrap,
    })
}

/// Apply what changed, in one undo step. Returns whether anything did.
pub fn set_look(s: &mut Session, new: &Look) -> Result<bool, String> {
    let old = look(s).ok_or_else(nothing)?;
    if *new == old {
        return Ok(false);
    }
    let mut edits = Vec::new();
    if new.fill != old.fill {
        edits.push(("shape.fill", json!({"color": new.fill})));
    }
    if new.stroke != old.stroke {
        edits.push(("shape.outline", json!({"color": new.stroke})));
    }
    if new.stroke_width != old.stroke_width {
        edits.push(("shape.outline", json!({"width": new.stroke_width})));
    }
    if (new.width, new.height) != (old.width, old.height) {
        edits.push((
            "arrange.bounds",
            json!({"width": new.width, "height": new.height}),
        ));
    }
    if new.rotation != old.rotation {
        edits.push(("arrange.rotation", json!({"degrees": new.rotation})));
    }
    if new.wrap != old.wrap {
        edits.push(("arrange.wrap", json!({"wrap": new.wrap})));
    }
    crate::operations::atomic(s, crate::t!("Shape Options"), |s| {
        for (command, options) in &edits {
            s.run(command, options).map_err(failed)?;
        }
        Ok(())
    })?;
    Ok(true)
}

/// Mirror the selected shape, so a line can lean the other way.
pub fn flip(s: &mut Session, vertical: bool) -> Result<(), String> {
    shape(s).ok_or_else(nothing)?;
    let direction = if vertical {
        "flipVertical"
    } else {
        "flipHorizontal"
    };
    s.run("arrange.rotate", &json!({"direction": direction}))
        .map(|_| ())
        .map_err(failed)
}

pub fn delete(s: &mut Session) -> Result<(), String> {
    shape(s).ok_or_else(nothing)?;
    s.run("text.delete", &json!({})).map(|_| ()).map_err(failed)
}
