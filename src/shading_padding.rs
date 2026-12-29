//! Space between a shaded paragraph's text and the top and bottom of its shading (#281).
//! It is a border in the shading's own colour whose distance from the text is the space, the
//! form DOCX, ODT and WordCraft share. WordCraft then draws neighbouring paragraphs with the
//! same borders, shading and indents as one block, with the space only at its two ends.
use serde_json::{Value, json};
use std::sync::Arc;
use wordcraft_doc::{
    Pos,
    props::{Border, BorderStyle, Borders, Rgb},
};
use wordcraft_engine::{CmdError, CmdResult, CommandSpec, Registry, Session};

/// The largest distance DOCX accepts between text and a paragraph border, points.
pub const MAX: f32 = 31.;
const LINE: f32 = 0.25;
const COMMAND: &str = "leaf.shadingPadding";

fn is_padding(edge: &Border, shading: Rgb) -> bool {
    // Thinner than the lines Leaf draws unless asked, so a border chosen in the same colour stays one.
    edge.style == BorderStyle::Single
        && (edge.width - LINE).abs() < 0.01
        && edge.color == Some(shading)
}

/// Remove the edges that only hold padding; returns the top and bottom space they held.
pub fn take(borders: &mut Borders, shading: Option<Rgb>) -> [f32; 2] {
    let Some(shading) = shading else {
        return [0.; 2];
    };
    [&mut borders.top, &mut borders.bottom].map(|edge| {
        edge.take_if(|b| is_padding(b, shading))
            .map_or(0., |b| b.space)
    })
}

/// Give the shading this space. A border the user can see keeps its look and moves away.
pub fn put(borders: &mut Borders, shading: Option<Rgb>, space: [f32; 2]) {
    let Some(shading) = shading else { return };
    for (edge, space) in [&mut borders.top, &mut borders.bottom]
        .into_iter()
        .zip(space)
    {
        if space <= 0. {
            continue;
        }
        match edge.as_mut().filter(|b| b.is_visible()) {
            Some(line) => line.space = space,
            None => {
                *edge = Some(Border {
                    color: Some(shading),
                    space,
                    ..Border::single(LINE)
                });
            }
        }
    }
}

/// Top and bottom space inside a resolved paragraph's shading, beside a visible border too.
pub fn space(borders: Option<Borders>, shading: Option<Rgb>) -> [f32; 2] {
    let borders = borders.filter(|_| shading.is_some()).unwrap_or_default();
    [borders.top, borders.bottom].map(|b| b.filter(Border::is_visible).map_or(0., |b| b.space))
}

/// Change one side ("top" or "bottom") of the selected shaded paragraphs, in points.
pub fn set(s: &mut Session, side: &str, points: f32) -> Result<(), String> {
    run(s, json!({"side":side,"space":points}))
}

/// Run an edit that replaces shading or borders and keep the space inside the shading, in the
/// new colour and in the same undo step. Without shading the space goes too.
pub fn preserving(
    s: &mut Session,
    label: &str,
    edit: impl FnOnce(&mut Session) -> Result<(), String>,
) -> Result<(), String> {
    let held: Vec<_> = crate::text_properties::paragraph_positions(s)
        .into_iter()
        .filter_map(|pos| {
            let p = s.doc.styles.resolve_para(&s.doc.para_at(&pos)?.props);
            let old = p.shading?;
            let space = take(&mut p.borders?, Some(old));
            (space != [0.; 2]).then(|| json!({"pos":pos,"old":old,"space":space}))
        })
        .collect();
    if held.is_empty() {
        return edit(s);
    }
    crate::operations::atomic(s, label, |s| {
        edit(s)?;
        run(s, json!({"held":held}))
    })
}

/// Run a formatting command; a new shading keeps the space inside it.
pub fn format(s: &mut Session, command: &str, args: &Value) -> Result<(), String> {
    if command == "para.align"
        && let Some(result) = args["value"]
            .as_str()
            .and_then(|align| crate::pictures::align_floating(s, align))
    {
        return result;
    }
    let run = |s: &mut Session| s.run(command, args).map(|_| ()).map_err(|e| e.to_string());
    if command == "para.shading" {
        preserving(s, crate::t!("Shading"), run)
    } else {
        run(s)
    }
}

fn run(s: &mut Session, args: Value) -> Result<(), String> {
    if s.registry.get(COMMAND).is_none() {
        let mut specs = s.registry.all().to_vec();
        specs.push(CommandSpec::new(COMMAND, "Shading", "Paragraph", command));
        s.registry = Arc::new(Registry::new(specs));
    }
    s.run(COMMAND, &args).map(|_| ()).map_err(|e| e.to_string())
}

fn command(s: &mut Session, args: &Value) -> CmdResult {
    let invalid = || CmdError::Params("Invalid shading space".into());
    let styles = s.doc.styles.clone();
    if let Some(held) = args["held"].as_array() {
        for item in held {
            let pos: Pos = serde_json::from_value(item["pos"].clone()).map_err(|_| invalid())?;
            let old: Rgb = serde_json::from_value(item["old"].clone()).map_err(|_| invalid())?;
            let space: [f32; 2] =
                serde_json::from_value(item["space"].clone()).map_err(|_| invalid())?;
            let p = s.doc.para_mut(pos.story, &pos.path)?;
            let now = styles.resolve_para(&p.props);
            let mut borders = now.borders.unwrap_or_default();
            take(&mut borders, Some(old));
            put(&mut borders, now.shading, space);
            p.props.borders = Some(borders);
            p.touch();
        }
        return Ok(json!({}));
    }
    let side = match args["side"].as_str() {
        Some("top") => 0,
        Some("bottom") => 1,
        _ => return Err(invalid()),
    };
    let points = args["space"]
        .as_f64()
        .map(|v| v as f32)
        .filter(|v| (0. ..=MAX).contains(v))
        .ok_or_else(invalid)?;
    wordcraft_engine::cmd::para::fmt(s, &|p| {
        let now = styles.resolve_para(p);
        if now.shading.is_none() {
            return;
        }
        let mut borders = now.borders.unwrap_or_default();
        let mut space = take(&mut borders, now.shading);
        space[side] = points;
        // No space left beside a border the user can see.
        if let Some(line) = [&mut borders.top, &mut borders.bottom][side].as_mut() {
            line.space = points;
        }
        put(&mut borders, now.shading, space);
        p.borders = Some(borders);
    })
}
