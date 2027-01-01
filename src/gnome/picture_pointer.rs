use super::*;
use serde_json::json;
use wordcraft_doc::para::InlineObject;
use wordcraft_gnome::drawings;

type PictureRect = (f32, f32, f32, f32);
type Grab = Option<(i8, i8)>;
pub(super) struct PictureDrag {
    document: (u64, u64),
    pos: Pos,
    page: usize,
    target_page: usize,
    edges: (i8, i8),
    inline: bool,
    /// Pictures keep their proportions when a corner moves; shapes do not.
    free: bool,
    rect: PictureRect,
    preview: PictureRect,
    start: (f64, f64),
    grab: (f32, f32),
    zoom: f32,
    moved: bool,
    valid: bool,
    destination: Option<Pos>,
    image: Option<gtk::cairo::ImageSurface>,
    /// The others selected with it, which move as far on the same page.
    others: Vec<PictureRect>,
    /// Whether it is one of several: a press without moving selects only this one.
    several: bool,
}

fn edges_at(rect: PictureRect, px: f32, py: f32, reach: f32) -> Option<(i8, i8)> {
    let (x, y, w, h) = rect;
    if px < x - reach || px > x + w + reach || py < y - reach || py > y + h + reach {
        return None;
    }
    let ex = if (px - x).abs() <= reach {
        -1
    } else if (px - x - w).abs() <= reach {
        1
    } else {
        0
    };
    let ey = if (py - y).abs() <= reach {
        -1
    } else if (py - y - h).abs() <= reach {
        1
    } else {
        0
    };
    Some((ex, ey))
}

/// What a press at a point does with the selected object: resize it by those edges, or move it
/// with `(0, 0)`. Inside a text box the press belongs to its text.
fn grab_at(object: &InlineObject, rect: PictureRect, px: f32, py: f32, reach: f32) -> Grab {
    let edges = edges_at(rect, px, py, reach)?;
    let (x, y, w, h) = rect;
    if matches!(object, InlineObject::Image { .. }) {
        return Some(edges);
    }
    if h < 2. * reach && w >= 2. * reach {
        // A level line has room for a handle at each end only.
        return Some((edges.0, if edges.0 == 0 { 0 } else { 1 }));
    }
    if !drawings::has_text(object) {
        return Some(edges);
    }
    let middle = |at: f32, from: f32, size: f32| (at - from - size / 2.).abs() <= reach;
    match edges {
        (0, 0) => None,
        // Between its handles, the border of a text box moves it.
        (_, 0) if !middle(py, y, h) => Some((0, 0)),
        (0, _) if !middle(px, x, w) => Some((0, 0)),
        edges => Some(edges),
    }
}

/// Whether a press inside a group is on the text of one of its boxes, which it goes to.
fn group_text_at(
    s: &Session,
    layout: &wordcraft_engine::layout::DocLayout,
    pos: &Pos,
    object: &InlineObject,
    page: usize,
    point: (f32, f32),
    edges: (i8, i8),
) -> bool {
    edges == (0, 0)
        && matches!(object, InlineObject::Group { .. })
        && drawings::at(s, layout, page, point, drawings::BORDER).as_ref() != Some(pos)
}

pub(super) fn picture_drag_begin(ui: &Rc<Ui>, x: f64, y: f64) -> bool {
    let mut current = ui.current.borrow_mut();
    let Some(doc) = current.as_mut() else {
        return false;
    };
    let Some((pos, object)) = drawings::selected(&doc.session) else {
        return false;
    };
    let Some(hit) = doc.session.layout().object(&pos, doc.session.page_hint) else {
        return false;
    };
    let Some(frame) = doc.page_frames[hit.page].compute_bounds(&ui.document_box) else {
        return false;
    };
    let z = doc.page_zoom(hit.page);
    let px = (x - frame.x() as f64) as f32 / z;
    let py = (y - frame.y() as f64) as f32 / z;
    let rect = (hit.rect.x, hit.rect.y, hit.rect.w, hit.rect.h);
    let several = drawings::several(&doc.session);
    let Some(mut edges) = grab_at(&object, rect, px, py, 7. / z) else {
        return false;
    };
    if several {
        edges = (0, 0);
    }
    let layout = doc.session.layout();
    if !several
        && group_text_at(
            &doc.session,
            &layout,
            &pos,
            &object,
            hit.page,
            (px, py),
            edges,
        )
    {
        return false;
    }
    let others = if several {
        let picked = drawings::picked(&doc.session);
        let hits = picked.iter().filter(|p| **p != pos);
        let hits = hits.filter_map(|p| layout.object(p, hit.page));
        hits.filter(|h| h.page == hit.page && h.floating())
            .map(|h| (h.rect.x, h.rect.y, h.rect.w, h.rect.h))
            .collect()
    } else {
        Vec::new()
    };
    let inline = drawings::is_inline(&object);
    // Crop the already rendered document representation once, retaining image crop/effects.
    let image = render_page(
        &mut doc.session,
        hit.page,
        1.0,
        adw::StyleManager::default().is_dark(),
    )
    .ok()
    .and_then(|r| {
        let left = hit.rect.x.floor().max(0.) as usize;
        let top = hit.rect.y.floor().max(0.) as usize;
        let w = (hit.rect.w.ceil() as usize).min((r.width as usize).saturating_sub(left));
        let h = (hit.rect.h.ceil() as usize).min((r.height as usize).saturating_sub(top));
        if w == 0 || h == 0 || w.saturating_mul(h) > 8_000_000 {
            return None;
        }
        let mut bytes = Vec::with_capacity(w * h * 4);
        for row in top..top + h {
            let start = (row * r.width as usize + left) * 4;
            bytes.extend_from_slice(&r.rgba[start..start + w * 4]);
        }
        for p in bytes.chunks_exact_mut(4) {
            if cfg!(target_endian = "little") {
                p.swap(0, 2)
            } else {
                p.rotate_right(1)
            }
        }
        gtk::cairo::ImageSurface::create_for_data(
            bytes,
            gtk::cairo::Format::ARgb32,
            w as i32,
            h as i32,
            w as i32 * 4,
        )
        .ok()
    });
    ui.document_box
        .set_cursor_from_name(Some(if edges == (0, 0) {
            "grabbing"
        } else {
            resize_cursor(edges)
        }));
    ui.picture_drag.replace(Some(PictureDrag {
        document: (doc.session.document_id(), doc.session.rev()),
        pos,
        page: hit.page,
        target_page: hit.page,
        edges,
        inline,
        free: !matches!(object, InlineObject::Image { .. }),
        rect,
        preview: rect,
        start: (x, y),
        grab: (
            (px - rect.0) / rect.2.max(1.),
            (py - rect.1) / rect.3.max(1.),
        ),
        zoom: z,
        moved: false,
        valid: true,
        destination: None,
        image,
        others,
        several,
    }));
    true
}

pub(super) fn picture_drag_at(ui: &Rc<Ui>, x: f64, y: f64) -> bool {
    let mut drag = ui.picture_drag.borrow_mut();
    let Some(drag) = drag.as_mut() else {
        return false;
    };
    let (dx, dy) = (
        (x - drag.start.0) as f32 / drag.zoom,
        (y - drag.start.1) as f32 / drag.zoom,
    );
    drag.moved = (x - drag.start.0).abs().max((y - drag.start.1).abs()) > 4.;
    let (rx, ry, w, h) = drag.rect;
    let mut current = ui.current.borrow_mut();
    let Some(doc) = current.as_mut() else {
        return true;
    };
    if drag.edges != (0, 0) {
        let (ex, ey) = drag.edges;
        let mut nw = if ex == 0 {
            w
        } else {
            (w + dx * ex as f32).clamp(1., 4000.)
        };
        let mut nh = if ey == 0 {
            h
        } else {
            (h + dy * ey as f32).clamp(1., 4000.)
        };
        if drag.free && h < 1. && (dy * ey as f32) < 6. {
            // A level line stays level unless it is clearly pulled down.
            nh = h;
        }
        if ex != 0 && ey != 0 && !drag.free {
            let scale = if (nw / w - 1.).abs() >= (nh / h - 1.).abs() {
                nw / w
            } else {
                nh / h
            };
            let scale = scale.clamp((1. / w).max(1. / h), (4000. / w).min(4000. / h));
            nw = w * scale;
            nh = h * scale;
        }
        drag.preview = (
            if ex < 0 && !drag.inline {
                rx + w - nw
            } else {
                rx
            },
            if ey < 0 && !drag.inline {
                ry + h - nh
            } else {
                ry
            },
            nw,
            nh,
        );
        drag.valid = true;
    } else {
        let target = doc.page_frames.iter().enumerate().find_map(|(page, f)| {
            let r = f.compute_bounds(&ui.document_box)?;
            (x >= r.x() as f64
                && x <= (r.x() + r.width()) as f64
                && y >= r.y() as f64
                && y <= (r.y() + r.height()) as f64)
                .then_some((page, r))
        });
        drag.valid = false;
        if let Some((page, r)) = target {
            let z = doc.page_zoom(page);
            let px = (x - r.x() as f64) as f32 / z;
            let py = (y - r.y() as f64) as f32 / z;
            let (pw, ph) = doc.sizes[page];
            let nx = (px - drag.grab.0 * w).clamp(0., (pw - w).max(0.));
            let ny = (py - drag.grab.1 * h).clamp(0., (ph - h).max(0.));
            let to = doc.session.layout().hit(page, px, py, drag.pos.story);
            if drag.several {
                // They keep their places with each other, so they stay on their page.
                drag.valid = page == drag.page && !drag.inline;
                if drag.valid {
                    drag.preview = (nx, ny, w, h);
                }
            } else if let Some(to) = to {
                drag.target_page = page;
                drag.preview = (nx, ny, w, h);
                drag.destination = Some(to);
                drag.valid = true;
            }
        }
    }
    ui.pointer_moved.set(drag.moved);
    for area in &doc.selection_areas {
        area.queue_draw()
    }
    true
}

pub(super) fn picture_drag_update(ui: &Rc<Ui>, dx: f64, dy: f64) -> bool {
    let start = ui.picture_drag.borrow().as_ref().map(|d| d.start);
    let Some(start) = start else { return false };
    picture_drag_at(ui, start.0 + dx, start.1 + dy);
    if let Some(r) = ui.document_box.compute_bounds(&ui.scroll) {
        ui.drag_point.set(Some((
            r.x() as f64 + start.0 + dx,
            r.y() as f64 + start.1 + dy,
        )));
        schedule_drag_scroll(ui);
    }
    true
}

pub(super) fn picture_drag_finish(ui: &Rc<Ui>) -> bool {
    let Some(drag) = ui.picture_drag.borrow_mut().take() else {
        return false;
    };
    stop_document_drag(ui);
    ui.document_box.set_cursor_from_name(None);
    if drag.moved && drag.valid && document_identity(ui) == Some(drag.document) {
        let (x, y, w, h) = drag.preview;
        tools_change(ui, |s| {
            if drag.several {
                return drawings::move_by(s, x - drag.rect.0, y - drag.rect.1);
            }
            drawings::select(s, &drag.pos)?;
            if drag.edges == (0, 0) {
                pictures::drop_at(s, drag.target_page, drag.destination.as_ref(), x, y)?;
            } else {
                let args = if drag.inline {
                    json!({"width":w,"height":h})
                } else {
                    json!({"x":x,"y":y,"width":w,"height":h,"page":drag.page})
                };
                s.run("arrange.bounds", &args).map_err(|e| e.to_string())?;
            }
            Ok(())
        });
    } else if drag.several && !drag.moved {
        if let Some(doc) = ui.current.borrow_mut().as_mut() {
            let _ = drawings::select(&mut doc.session, &drag.pos);
        }
    }
    refresh_selection(ui);
    true
}

pub(super) fn picture_drag_cancel(ui: &Rc<Ui>) -> bool {
    let active = ui.picture_drag.borrow_mut().take().is_some();
    if active {
        ui.document_box.set_cursor_from_name(None);
        stop_document_drag(ui);
        refresh_selection(ui)
    }
    active
}

/// The frames on a page of those selected with the first one, when there are several.
fn other_frames(ui: &Rc<Ui>, page: usize) -> Option<Vec<PictureRect>> {
    let mut current = ui.current.try_borrow_mut().ok()?;
    let session = &mut current.as_mut()?.session;
    if !drawings::several(session) {
        return None;
    }
    let (layout, picked) = (session.layout(), drawings::picked(session));
    let hits = picked.iter().skip(1).filter_map(|p| layout.object(p, page));
    let hits = hits.filter(|hit| hit.page == page);
    Some(
        hits.map(|h| (h.rect.x, h.rect.y, h.rect.w, h.rect.h))
            .collect(),
    )
}

pub(super) fn paint_picture_frame(ui: &Rc<Ui>, cr: &gtk::cairo::Context, page: usize, zoom: f64) {
    let drag = ui.picture_drag.borrow();
    let preview = drag.as_ref().filter(|d| d.target_page == page && d.moved);
    let rect = preview.map(|d| d.preview).or_else(|| {
        let mut c = ui.current.try_borrow_mut().ok()?;
        let d = c.as_mut()?;
        let (pos, _) = drawings::selected(&d.session)?;
        let hit = d.session.layout().object(&pos, d.session.page_hint)?;
        (hit.page == page).then_some((hit.rect.x, hit.rect.y, hit.rect.w, hit.rect.h))
    });
    let (bg, _) = selection_colors(&ui.document_box, true);
    let outline = |(x, y, w, h): PictureRect| {
        cr.set_source_rgba(bg.red() as f64, bg.green() as f64, bg.blue() as f64, 0.95);
        cr.set_line_width(1.5);
        let [x, y, w, h] = [x, y, w, h].map(|v| f64::from(v) * zoom);
        cr.rectangle(x, y, w, h);
        let _ = cr.stroke();
    };
    let several = match preview {
        Some(drag) => {
            let (dx, dy) = (drag.preview.0 - drag.rect.0, drag.preview.1 - drag.rect.1);
            for (x, y, w, h) in &drag.others {
                outline((x + dx, y + dy, *w, *h));
            }
            drag.several
        }
        None => {
            let others = other_frames(ui, page);
            others.iter().flatten().for_each(|rect| outline(*rect));
            others.is_some()
        }
    };
    let Some((x, y, w, h)) = rect else { return };
    let (x, y, w, h) = (
        x as f64 * zoom,
        y as f64 * zoom,
        w as f64 * zoom,
        h as f64 * zoom,
    );
    let _ = cr.save();
    if let Some(image) = preview.and_then(|d| d.image.as_ref()) {
        let _ = cr.save();
        cr.rectangle(x, y, w, h);
        cr.clip();
        cr.translate(x, y);
        cr.scale(w / image.width() as f64, h / image.height() as f64);
        if cr.set_source_surface(image, 0., 0.).is_ok() {
            let _ = cr.paint_with_alpha(0.88);
        }
        let _ = cr.restore();
    }
    cr.set_source_rgba(bg.red() as f64, bg.green() as f64, bg.blue() as f64, 0.95);
    cr.set_line_width(1.5);
    cr.rectangle(x, y, w, h);
    let _ = cr.stroke();
    if several {
        // They move together, but each one is resized on its own.
        let _ = cr.restore();
        return;
    }
    for (hx, hy) in [
        (x, y),
        (x + w / 2., y),
        (x + w, y),
        (x, y + h / 2.),
        (x + w, y + h / 2.),
        (x, y + h),
        (x + w / 2., y + h),
        (x + w, y + h),
    ] {
        cr.rectangle(hx - 3., hy - 3., 6., 6.);
        let _ = cr.fill();
    }
    let _ = cr.restore();
}

pub(super) fn picture_hover(ui: &Rc<Ui>, x: f64, y: f64) -> Option<&'static str> {
    let mut c = ui.current.try_borrow_mut().ok()?;
    let d = c.as_mut()?;
    let layout = d.session.layout();
    if let Some((pos, object)) = drawings::selected(&d.session) {
        if let Some(hit) = layout.object(&pos, d.session.page_hint) {
            let r = d
                .page_frames
                .get(hit.page)?
                .compute_bounds(&ui.document_box)?;
            let z = d.page_zoom(hit.page);
            let point = ((x - r.x() as f64) as f32 / z, (y - r.y() as f64) as f32 / z);
            let rect = (hit.rect.x, hit.rect.y, hit.rect.w, hit.rect.h);
            if let Some(edges) = grab_at(&object, rect, point.0, point.1, 7. / z)
                .filter(|_| !drawings::several(&d.session))
                .filter(|edges| {
                    let (s, page) = (&d.session, hit.page);
                    !group_text_at(s, &layout, &pos, &object, page, point, *edges)
                })
            {
                return Some(if edges == (0, 0) {
                    "grab"
                } else {
                    resize_cursor(edges)
                });
            }
        }
    }
    // Unselected images advertise selection, without nonexistent resize handles.
    for (page, frame) in d.page_frames.iter().enumerate() {
        let Some(r) = frame.compute_bounds(&ui.document_box) else {
            continue;
        };
        let z = d.page_zoom(page) as f64;
        let (px, py) = (
            ((x - r.x() as f64) / z) as f32,
            ((y - r.y() as f64) / z) as f32,
        );
        if let Some(pos) = drawings::at(&d.session, &layout, page, (px, py), drawings::BORDER) {
            let several = drawings::several(&d.session);
            return Some(if several && drawings::picked(&d.session).contains(&pos) {
                "grab"
            } else {
                "pointer"
            });
        }
    }
    None
}
fn resize_cursor(edges: (i8, i8)) -> &'static str {
    match edges {
        (-1, -1) | (1, 1) => "nwse-resize",
        (-1, 1) | (1, -1) => "nesw-resize",
        (_, 0) if edges.0 != 0 => "ew-resize",
        (0, _) if edges.1 != 0 => "ns-resize",
        _ => "grab",
    }
}
