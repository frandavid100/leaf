//! Shapes and text boxes, and what they share with pictures: selecting, moving and resizing.
use serde_json::json;
use wordcraft_doc::{
    Pos,
    para::{InlineObject, OBJ, Wrap},
    props::Rgb,
};
use wordcraft_engine::{Session, cmd::objects, layout::DocLayout};

/// The shapes that can be drawn: the name used in actions, and the engine's kind and options.
pub const SHAPES: [&str; 6] = ["arrow", "line", "rectangle", "rounded", "ellipse", "block"];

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

/// The selected shape, text box or group, when it is the whole selection.
pub fn shape(s: &Session) -> Option<(Pos, &InlineObject)> {
    objects::object_selection(s)
        .filter(|(_, o)| matches!(o, InlineObject::Shape { .. } | InlineObject::Group { .. }))
}

/// Everything selected as an object: the first one and those added to it.
pub fn picked(s: &Session) -> Vec<Pos> {
    if s.also_selected.is_empty() {
        return objects::object_selection(s)
            .map(|(pos, _)| vec![pos])
            .unwrap_or_default();
    }
    objects::picked_objects(s)
}

/// Whether two or more objects are selected together.
pub fn several(s: &Session) -> bool {
    !s.also_selected.is_empty() && objects::picked_objects(s).len() > 1
}

/// Select these objects together; the first one is the one the menus are about.
pub fn pick(s: &mut Session, objects: &[Pos]) -> Result<(), String> {
    let first = objects.first().ok_or_else(nothing)?;
    select(s, first)?;
    if objects.len() > 1 {
        s.run("select.addObject", &json!({"objects": objects[1..]}))
            .map_err(failed)?;
    }
    Ok(())
}

/// Add an object to the selected ones, or take it out. The last one stays selected.
pub fn toggle(s: &mut Session, pos: &Pos) -> Result<(), String> {
    let mut objects = picked(s);
    if objects.is_empty() {
        objects.extend(selected(s).map(|(pos, _)| pos));
    }
    match objects.iter().position(|p| p == pos) {
        Some(_) if objects.len() == 1 => return Ok(()),
        Some(i) => drop(objects.remove(i)),
        None => objects.push(pos.clone()),
    }
    pick(s, &objects)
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
            Some(InlineObject::Shape { .. } | InlineObject::Group { .. }) => {
                return Some(hit.pos());
            }
            _ => {}
        }
    }
    None
}

pub fn select(s: &mut Session, pos: &Pos) -> Result<(), String> {
    if !matches!(
        s.doc.para_at(pos).and_then(|p| p.object_at(pos.off)),
        Some(InlineObject::Image { .. } | InlineObject::Shape { .. } | InlineObject::Group { .. })
    ) {
        return Err(nothing());
    }
    let end = Pos {
        off: pos.off + OBJ.len_utf8(),
        ..pos.clone()
    };
    // The same selection again would keep what was selected with it.
    s.also_selected.clear();
    crate::selection::select_range(s, pos, &end)
}

/// Drawing never replaces the selected text: the new object goes after it.
fn collapse(s: &mut Session) -> Result<(), String> {
    let (_, end) = s.sel.ordered();
    crate::selection::set_caret(s, &end, false)
}

/// Draw one of [`SHAPES`] at the caret and select it.
pub fn insert_shape(s: &mut Session, name: &str) -> Result<(), String> {
    let (options, wrap) = match name {
        "arrow" => (
            json!({"kind": "straightConnector", "width": 144, "height": 0, "arrow": "end"}),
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
        _ => return Err(format!("Unknown shape {name}")),
    };
    crate::operations::atomic(s, crate::t!("Insert Shape"), |s| {
        collapse(s)?;
        s.run("insert.shape", &options).map_err(failed)?;
        s.run("arrange.wrap", &json!({"wrap": wrap}))
            .map_err(failed)?;
        let (pos, _) = objects::selected(s).ok_or_else(nothing)?;
        select(s, &pos)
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

/// Delete every selected object.
pub fn delete(s: &mut Session) -> Result<(), String> {
    let mut objects = picked(s);
    if objects.is_empty() {
        return Err(nothing());
    }
    // The last one first, so the places of the others hold.
    objects.sort();
    crate::operations::atomic(s, crate::t!("Delete Shape"), |s| {
        for pos in objects.iter().rev() {
            select(s, pos)?;
            s.run("text.delete", &json!({})).map_err(failed)?;
        }
        Ok(())
    })
}

/// Move every selected object as far, on its page. Those in line with the text stay there.
pub fn move_by(s: &mut Session, dx: f32, dy: f32) -> Result<(), String> {
    let objects = picked(s);
    crate::operations::atomic(s, crate::t!("Move"), |s| {
        for pos in &objects {
            select(s, pos)?;
            if objects::object_selection(s).is_some_and(|(_, o)| !is_inline(o)) {
                s.run("arrange.nudge", &json!({"dx": dx, "dy": dy}))
                    .map_err(failed)?;
            }
        }
        pick(s, &objects)
    })
}

/// How an object goes over or under the others: the name used in actions, which is the engine's.
pub const ORDERS: [&str; 4] = ["front", "forward", "backward", "back"];

/// What can be done now with the objects selected, among the others of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Arrange {
    pub up: bool,
    pub down: bool,
    pub group: bool,
    pub ungroup: bool,
}

pub fn arrange_state(s: &mut Session) -> Arrange {
    if wordcraft_engine::cmd::protect::enforced(&s.doc) {
        return Arrange::default();
    }
    let moves = objects::order_moves(s);
    Arrange {
        up: moves.up,
        down: moves.down,
        group: several(s),
        ungroup: !several(s)
            && matches!(shape(s), Some((_, o @ InlineObject::Group { .. })) if !o.is_canvas()),
    }
}

/// Put the selected objects over or under the others.
pub fn order(s: &mut Session, to: &str) -> Result<(), String> {
    s.run("arrange.order", &json!({"to": to}))
        .map(|_| ())
        .map_err(failed)
}

/// Why these objects can't be one group, in words for the person.
fn why_not_group(s: &mut Session) -> Option<&'static str> {
    let objects = picked(s);
    let layout = s.layout();
    let page = |pos: &Pos| layout.object(pos, s.page_hint).map(|hit| hit.page);
    let object = |pos: &Pos| s.doc.para_at(pos).and_then(|p| p.object_at(pos.off));
    if objects.iter().any(|p| p.path.depth() > 0) {
        return Some(crate::t!(
            "Images and shapes inside a table cannot be grouped."
        ));
    }
    if objects.iter().filter_map(object).any(is_inline) {
        return Some(crate::t!(
            "An image in line with the text cannot be grouped. Choose another text wrapping for it first."
        ));
    }
    let first = objects.first()?;
    if objects
        .iter()
        .any(|p| p.story != first.story || page(p) != page(first))
    {
        return Some(crate::t!(
            "Only images and shapes on the same page can be grouped."
        ));
    }
    None
}

pub fn group(s: &mut Session) -> Result<(), String> {
    if let Some(why) = why_not_group(s) {
        return Err(why.into());
    }
    s.run("arrange.group", &json!({}))
        .map(|_| ())
        .map_err(failed)
}

pub fn ungroup(s: &mut Session) -> Result<(), String> {
    s.run("arrange.ungroup", &json!({}))
        .map(|_| ())
        .map_err(failed)
}
