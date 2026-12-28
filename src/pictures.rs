//! Inline picture operations through the public engine commands.
use serde_json::json;
use std::path::Path;
use wordcraft_doc::{
    Pos, StoryRef,
    para::{Anchor, Float, FloatAlign, InlineObject, Wrap},
};
use wordcraft_engine::{Session, cmd::objects};

pub fn selected(s: &Session) -> Option<(Pos, f32, f32)> {
    let (pos, obj) = if s.sel.is_collapsed() {
        objects::selected(s)?
    } else {
        let (p, o) = objects::object_selection(s)?;
        (p, o.clone())
    };
    match obj {
        InlineObject::Image { w, h, .. } => Some((pos, w, h)),
        _ => None,
    }
}
/// The selected picture's own file, as it is stored, and its extension.
pub fn file(s: &Session) -> Result<(std::sync::Arc<Vec<u8>>, &'static str), String> {
    let object = selected(s).and_then(|(pos, _, _)| s.doc.para_at(&pos)?.object_at(pos.off));
    let Some(InlineObject::Image { media, .. }) = object else {
        return Err(wordcraft_gnome::t!("Select an Image").into());
    };
    let bytes = s
        .doc
        .media
        .get(media)
        .filter(|bytes| !bytes.is_empty())
        .ok_or(wordcraft_gnome::t!("The image is not in the document"))?;
    let starts = |magic: &[u8]| bytes.starts_with(magic);
    let extension = if starts(b"\x89PNG") {
        "png"
    } else if starts(b"\xff\xd8") {
        "jpg"
    } else if starts(b"GIF8") {
        "gif"
    } else if starts(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "webp"
    } else if starts(b"BM") {
        "bmp"
    } else if starts(b"II*\0") || starts(b"MM\0*") {
        "tif"
    } else if let Some((_, _, extension)) = wordcraft_render::metafile_size(bytes) {
        extension
    } else if bytes.windows(4).take(4096).any(|part| part == b"<svg") {
        "svg"
    } else {
        return Err(wordcraft_gnome::t!("Could Not Read Image").into());
    };
    Ok((bytes.clone(), extension))
}
pub fn select(s: &mut Session, pos: &Pos) -> Result<(), String> {
    if !matches!(
        s.doc.para_at(pos).and_then(|p| p.object_at(pos.off)),
        Some(InlineObject::Image { .. })
    ) {
        return Err(wordcraft_gnome::t!("Select an Image").into());
    }
    crate::selection::select_range(
        s,
        pos,
        &Pos {
            off: pos.off + wordcraft_doc::para::OBJ.len_utf8(),
            ..pos.clone()
        },
    )
}
pub fn insert(s: &mut Session, path: &Path) -> Result<(), String> {
    let p = path
        .to_str()
        .ok_or(wordcraft_gnome::t!("The path is not UTF-8"))?;
    insert_args(s, &json!({"path":p}))
}
/// Clipboard data follows the same validated engine path as an image file.
pub fn insert_data(s: &mut Session, data: &[u8]) -> Result<(), String> {
    insert_args(
        s,
        &json!({"data":wordcraft_engine::cmd::insert::base64_encode(data)}),
    )
}
fn text_width(s: &Session, pos: &Pos) -> f32 {
    let block = pos.path.0.first().copied().unwrap_or(0) as usize;
    let section = s.doc.section_index_of(block);
    s.doc.sections()[section].1.text_width()
}
fn insert_args(s: &mut Session, args: &serde_json::Value) -> Result<(), String> {
    crate::operations::atomic(s, wordcraft_gnome::t!("Insert Image"), |s| {
        s.run("insert.picture", args).map_err(|e| e.to_string())?;
        let Some((pos, width, _)) = selected(s) else {
            return Err(
                wordcraft_gnome::t!("Images cannot be inserted inside a drawing canvas").into(),
            );
        };
        select(s, &pos)?;
        let max = text_width(s, &pos);
        if width > max {
            s.run("picture.size", &json!({"width":max}))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    })
}

/// What a replacement does with the size of the image it takes the place of. None of them
/// stretches the new image.
pub const FITS: [&str; 4] = ["width", "frame", "fill", "original"];

/// Whether an image of `pixels` would leave the selected image's frame when it keeps the width,
/// so the user has a size to choose.
pub fn replacement_changes_shape(s: &Session, pixels: (u32, u32)) -> bool {
    let Some((_, w, h)) = selected(s) else {
        return false;
    };
    let height = w * pixels.1 as f32 / pixels.0.max(1) as f32;
    (height - h).abs() > h * 0.01
}

/// Replace the selected image, keeping its place, wrapping, caption and description.
/// `fit` is one of [`FITS`].
pub fn replace(s: &mut Session, path: &Path, fit: &str) -> Result<(), String> {
    let path = path
        .to_str()
        .ok_or(wordcraft_gnome::t!("The path is not UTF-8"))?;
    let (_, w, h) = selected(s).ok_or(wordcraft_gnome::t!("Select an Image"))?;
    register(s, "leaf.pictureFit", "Replace Image", fit_command);
    crate::operations::atomic(s, wordcraft_gnome::t!("Replace Image"), |s| {
        // The engine keeps the width, takes the new proportions and drops the old crop.
        s.run("picture.change", &json!({"path":path}))
            .map_err(|e| e.to_string())?;
        if fit == "original" {
            original(s)?;
            let (pos, width, _) = selected(s).ok_or(wordcraft_gnome::t!("Select an Image"))?;
            let max = text_width(s, &pos);
            if width > max {
                s.run("picture.size", &json!({"width":max}))
                    .map_err(|e| e.to_string())?;
            }
        } else if fit != "width" {
            s.run("leaf.pictureFit", &json!({"fit":fit,"width":w,"height":h}))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    })
}

/// Fit the image that `picture.change` just placed into the previous frame. The engine's crop
/// command would also move a floating image by what it trims.
fn fit_command(s: &mut Session, v: &serde_json::Value) -> wordcraft_engine::CmdResult {
    use wordcraft_engine::CmdError;
    let side = |name: &str| {
        v[name]
            .as_f64()
            .map(|n| n as f32)
            .filter(|n| n.is_finite() && *n > 0.)
            .ok_or_else(|| CmdError::Params("Invalid image size".into()))
    };
    let (width, height) = (side("width")?, side("height")?);
    let (pos, _, _) = selected(s).ok_or_else(|| CmdError::Disabled("Select an image".into()))?;
    let p = s.doc.para_mut(pos.story, &pos.path)?;
    let Some(InlineObject::Image { w, h, crop, .. }) = p.object_at_mut(pos.off) else {
        return Err(CmdError::Disabled("Select an image".into()));
    };
    let (contain, cover) = {
        let (x, y) = (width / *w, height / *h);
        (x.min(y), x.max(y))
    };
    match v["fit"].as_str() {
        Some("frame") => (*w, *h) = (*w * contain, *h * contain),
        Some("fill") => {
            // Fractions of the source trimmed on each side (left, top, right, bottom).
            let x = (1. - width / (*w * cover)).max(0.) / 2.;
            let y = (1. - height / (*h * cover)).max(0.) / 2.;
            *crop = [x, y, x, y];
            (*w, *h) = (width, height);
        }
        _ => return Err(CmdError::Params("Invalid image size choice".into())),
    }
    p.touch();
    Ok(json!({}))
}
pub fn resize(
    s: &mut Session,
    width: f32,
    height: f32,
    lock: bool,
    width_changed: bool,
) -> Result<(), String> {
    selected(s).ok_or(wordcraft_gnome::t!("Select an Image"))?;
    if !width.is_finite()
        || !height.is_finite()
        || !(1.0..=4000.0).contains(&width)
        || !(1.0..=4000.0).contains(&height)
    {
        return Err(wordcraft_gnome::t!("Size must be between 1 and 4000 points").into());
    }
    // The engine preserves proportions when only one dimension is supplied.
    let args = if !lock {
        json!({"width":width,"height":height,"lockAspect":false})
    } else if width_changed {
        json!({"width":width})
    } else {
        json!({"height":height})
    };
    s.run("picture.size", &args).map_err(|e| e.to_string())?;
    Ok(())
}
pub fn original(s: &mut Session) -> Result<(), String> {
    selected(s).ok_or(wordcraft_gnome::t!("Select an Image"))?;
    s.run("picture.size", &json!({"original":true}))
        .map_err(|e| e.to_string())?;
    Ok(())
}
pub fn delete(s: &mut Session) -> Result<(), String> {
    let (p, _, _) = selected(s).ok_or(wordcraft_gnome::t!("Select an Image"))?;
    select(s, &p)?;
    s.run("text.delete", &json!({}))
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn layout(s: &Session) -> Option<Float> {
    let (p, _, _) = selected(s)?;
    match s.doc.para_at(&p)?.object_at(p.off)? {
        InlineObject::Image { float, .. } => Some(float.clone()),
        _ => None,
    }
}

/// Add a Leaf command once to this session's registry.
fn register(
    s: &mut Session,
    id: &'static str,
    title: &'static str,
    command: fn(&mut Session, &serde_json::Value) -> wordcraft_engine::CmdResult,
) {
    use wordcraft_engine::{CommandSpec, Registry};
    if s.registry.get(id).is_none() {
        let mut specs = s.registry.all().to_vec();
        specs.push(CommandSpec::new(id, title, "Image", command));
        s.registry = std::sync::Arc::new(Registry::new(specs));
    }
}

/// The selected image's transparency, from 0 (opaque) to 100 percent (invisible).
pub fn transparency_of(object: &InlineObject) -> Option<f64> {
    match object {
        InlineObject::Image { fx, .. } => Some(fx.clamped().transparency as f64 / 1000.),
        _ => None,
    }
}

/// Change the editable picture property. The engine's `picture.transparency` rewrites the
/// pixels instead, so reopening the document could not recover the original image.
pub fn transparency(s: &mut Session, percent: f64) -> Result<(), String> {
    if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
        return Err(
            wordcraft_gnome::t!("Image transparency must be between 0 and 100 percent.").into(),
        );
    }
    register(
        s,
        "leaf.pictureTransparency",
        "Image Transparency",
        transparency_command,
    );
    s.run("leaf.pictureTransparency", &json!({"percent":percent}))
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn transparency_command(s: &mut Session, v: &serde_json::Value) -> wordcraft_engine::CmdResult {
    use wordcraft_engine::CmdError;
    let percent = v["percent"]
        .as_f64()
        .filter(|p| (0.0..=100.0).contains(p))
        .ok_or_else(|| CmdError::Params("Invalid image transparency".into()))?;
    let (pos, _, _) = selected(s).ok_or_else(|| CmdError::Disabled("Select an image".into()))?;
    let p = s.doc.para_mut(pos.story, &pos.path)?;
    let Some(InlineObject::Image { fx, .. }) = p.object_at_mut(pos.off) else {
        return Err(CmdError::Disabled("Select an image".into()));
    };
    fx.transparency = (percent * 1000.).round() as i32;
    p.touch();
    Ok(json!({}))
}

/// Points of a new image border when only its color or style is chosen.
pub const DEFAULT_BORDER: f32 = 1.;

/// The families offered for an image border. Imported lines keep their exact dash and
/// compound type until another family is chosen.
pub const BORDER_STYLES: [&str; 5] = ["none", "solid", "dashed", "dotted", "double"];

pub fn outline_of(object: &InlineObject) -> Option<wordcraft_doc::picfx::PicOutline> {
    match object {
        InlineObject::Image { fx, .. } => fx.outline,
        _ => None,
    }
}

pub fn border_style(outline: Option<&wordcraft_doc::picfx::PicOutline>) -> &'static str {
    use wordcraft_doc::picfx::OutlineDash;
    match outline {
        None => "none",
        Some(o) if !o.compound.is_single() => "double",
        Some(o) => match o.dash {
            OutlineDash::Solid => "solid",
            OutlineDash::Dot | OutlineDash::SystemDot => "dotted",
            _ => "dashed",
        },
    }
}

/// Change one or more of the image border's `style`, `width` (points) and `color` (RRGGBB).
/// What is left out stays as it is; a width or color on a borderless image adds a border.
pub fn border(s: &mut Session, change: &serde_json::Value) -> Result<(), String> {
    register(s, "leaf.pictureBorder", "Image Border", border_command);
    s.run("leaf.pictureBorder", change)
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn border_command(s: &mut Session, v: &serde_json::Value) -> wordcraft_engine::CmdResult {
    use wordcraft_doc::{
        picfx::{CompoundLine, MAX_OUTLINE, OutlineDash, PicOutline},
        props::Rgb,
    };
    use wordcraft_engine::CmdError;
    let invalid = || CmdError::Params("Invalid image border".into());
    let width = match &v["width"] {
        serde_json::Value::Null => None,
        w => Some(
            w.as_f64()
                .map(|w| w as f32)
                .filter(|w| *w > 0. && *w <= MAX_OUTLINE)
                .ok_or_else(invalid)?,
        ),
    };
    let color = match &v["color"] {
        serde_json::Value::Null => None,
        c => Some(c.as_str().and_then(Rgb::parse).ok_or_else(invalid)?),
    };
    let style = match &v["style"] {
        serde_json::Value::Null => None,
        c => Some(
            c.as_str()
                .filter(|c| BORDER_STYLES.contains(c))
                .ok_or_else(invalid)?,
        ),
    };
    let (pos, _, _) = selected(s).ok_or_else(|| CmdError::Disabled("Select an image".into()))?;
    let p = s.doc.para_mut(pos.story, &pos.path)?;
    let Some(InlineObject::Image { fx, float, .. }) = p.object_at_mut(pos.off) else {
        return Err(CmdError::Disabled("Select an image".into()));
    };
    let old = fx.outline;
    let base = old.unwrap_or_else(|| {
        PicOutline::new(
            Rgb::BLACK,
            DEFAULT_BORDER,
            OutlineDash::Solid,
            CompoundLine::Single,
        )
    });
    let (dash, compound) = match style {
        None => (base.dash, base.compound),
        Some("dashed") => (OutlineDash::Dash, CompoundLine::Single),
        Some("dotted") => (OutlineDash::SystemDot, CompoundLine::Single),
        Some("double") => (OutlineDash::Solid, CompoundLine::Double),
        Some(_) => (OutlineDash::Solid, CompoundLine::Single),
    };
    let new = (style != Some("none")).then(|| {
        PicOutline::new(
            color.unwrap_or(base.color),
            width.unwrap_or(base.points()),
            dash,
            compound,
        )
    });
    // Half of the line lies outside the image: keep that much room, unless the document
    // already reserves more for something else.
    let half = |o: Option<PicOutline>| o.map_or(0., |o| o.points() / 2.);
    let (before, after) = (half(old), half(new));
    for room in &mut float.effect {
        if *room <= before * 2. + 0.01 {
            *room = after;
        } else {
            *room = room.max(after);
        }
    }
    fx.outline = new;
    p.touch();
    Ok(json!({}))
}

/// How text and image share the page, as offered in Leaf.
pub const WRAPS: [&str; 5] = [
    "inline",
    "square",
    "topAndBottom",
    "behindText",
    "inFrontOfText",
];
pub const ALIGNMENTS: [&str; 3] = ["left", "center", "right"];

/// One of [`WRAPS`], or `None` for the contour wrapping of imported documents.
pub fn wrap_name(float: &Float) -> Option<&'static str> {
    Some(match float.wrap {
        Wrap::Inline => "inline",
        Wrap::Square => "square",
        Wrap::TopAndBottom => "topAndBottom",
        Wrap::BehindText => "behindText",
        Wrap::InFrontOfText => "inFrontOfText",
        Wrap::Tight | Wrap::Through => return None,
    })
}

/// One of [`ALIGNMENTS`], or `None` when the image is in the text or has a position of its own.
pub fn alignment(float: &Float) -> Option<&'static str> {
    if float.wrap == Wrap::Inline || !matches!(float.h_rel, Anchor::Column | Anchor::Margin) {
        return None;
    }
    match float.h_align? {
        FloatAlign::Start => Some("left"),
        FloatAlign::Center => Some("center"),
        FloatAlign::End => Some("right"),
        _ => None,
    }
}

/// Change one or more of the image's `wrap`, `align` and `distance` (points) in one undo step.
/// What is left out stays as it is, except that an image leaving the text needs a first
/// position: the left side, beside its paragraph.
pub fn arrange(s: &mut Session, change: &serde_json::Value) -> Result<(), String> {
    if change["distance"]
        .as_f64()
        .is_some_and(|d| !(0.0..=144.0).contains(&d))
    {
        return Err(wordcraft_gnome::t!("Image spacing must be between 0 and 144 points.").into());
    }
    register(s, "leaf.pictureLayout", "Image Placement", arrange_command);
    s.run("leaf.pictureLayout", change)
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn arrange_command(s: &mut Session, v: &serde_json::Value) -> wordcraft_engine::CmdResult {
    use wordcraft_engine::CmdError;
    let choice = |name: &str, allowed: &[&str]| match &v[name] {
        serde_json::Value::Null => Ok(None),
        c => c
            .as_str()
            .filter(|c| allowed.contains(c))
            .map(Some)
            .ok_or_else(|| CmdError::Params("Invalid image placement".into())),
    };
    let (wrap, align) = (choice("wrap", &WRAPS)?, choice("align", &ALIGNMENTS)?);
    let distance = match &v["distance"] {
        serde_json::Value::Null => None,
        d => Some(
            d.as_f64()
                .filter(|d| (0.0..=144.0).contains(d))
                .ok_or_else(|| CmdError::Params("Invalid image spacing".into()))?
                as f32,
        ),
    };
    let (pos, _, _) = selected(s).ok_or_else(|| CmdError::Disabled("Select an image".into()))?;
    let p = s.doc.para_mut(pos.story, &pos.path)?;
    let Some(InlineObject::Image { float, .. }) = p.object_at_mut(pos.off) else {
        return Err(CmdError::Disabled("Select an image".into()));
    };
    if let Some(wrap) = wrap {
        if float.wrap == Wrap::Inline && wrap != "inline" {
            float.h_rel = Anchor::Column;
            float.v_rel = Anchor::Paragraph;
            float.h_align = Some(FloatAlign::Start);
            float.v_align = None;
            (float.x, float.y) = (0., 0.);
            // An image in the text has one visible distance; use it on every side.
            (float.dist_top, float.dist_bottom) = (float.dist, float.dist);
        }
        float.wrap = match wrap {
            "inline" => Wrap::Inline,
            "topAndBottom" => Wrap::TopAndBottom,
            "behindText" => Wrap::BehindText,
            "inFrontOfText" => Wrap::InFrontOfText,
            _ => Wrap::Square,
        };
    }
    if let Some(align) = align {
        if float.wrap == Wrap::Inline {
            return Err(CmdError::Disabled(
                "An image in line with the text has no position of its own".into(),
            ));
        }
        // Only the horizontal position changes: the height on the page stays.
        float.h_rel = Anchor::Column;
        float.x = 0.;
        float.h_align = Some(match align {
            "center" => FloatAlign::Center,
            "right" => FloatAlign::End,
            _ => FloatAlign::Start,
        });
    }
    if let Some(distance) = distance {
        float.dist = distance;
        float.dist_top = distance;
        float.dist_bottom = distance;
    }
    p.touch();
    Ok(json!({}))
}

/// Commit a page-aware drop atomically. A rejected engine anchor must not strand
/// the object on another page or clip it at the original sheet edge.
pub fn drop_at(
    s: &mut Session,
    page: usize,
    to: Option<&Pos>,
    x: f32,
    y: f32,
) -> Result<(), String> {
    let (_, _, _) = selected(s).ok_or(wordcraft_gnome::t!("Select an Image"))?;
    let inline = layout(s).is_some_and(|f| f.wrap == Wrap::Inline);
    let snapshot = s.edit_snapshot();
    let hint = s.page_hint;
    let args = if inline {
        json!({"to":to.ok_or(wordcraft_gnome::t!("Choose a destination inside the document."))?})
    } else {
        json!({"page":page,"x":x,"y":y})
    };
    let result=crate::captions::image_bounds(s,&args).and_then(|_|{
        if !inline{
            let (pos,_,_)=selected(s).ok_or(wordcraft_gnome::t!("Select an Image"))?;
            if s.layout().object(&pos,page).is_none_or(|hit|hit.page!=page){
                return Err(wordcraft_gnome::t!("WordCraft cannot anchor this image on the destination page. Its original position has been kept.").into())
            }
        }
        Ok(())
    });
    if result.is_err() {
        s.restore(snapshot);
        s.page_hint = hint;
    }
    result
}

/// Whether the document has a picture that is only a link to a file outside it. Leaf keeps the
/// link when saving DOCX and never fetches it. See `vendor/craft-docx/src/linked.rs`.
pub fn has_linked(doc: &wordcraft_doc::Document) -> bool {
    fn linked(object: &InlineObject) -> bool {
        match object {
            InlineObject::Image { media, .. } => media.starts_with("linked:"),
            InlineObject::Group { children, .. } => children.iter().any(|c| linked(&c.obj)),
            _ => false,
        }
    }
    std::iter::once(StoryRef::Body)
        .chain(doc.parts.keys().copied().map(StoryRef::Part))
        .any(|story| {
            doc.para_paths(story)
                .iter()
                .filter_map(|path| doc.para(story, path))
                .any(|p| p.objects.iter().any(linked))
        })
}
