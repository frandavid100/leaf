use super::*;

pub(super) fn selection_float_state(s: &Session) -> (Pos, usize) {
    let count = s.doc.para_at(&s.sel.focus).map_or(0, |p| {
        p.objects
            .iter()
            .filter(|o| o.is_floating() && o.is_drawing())
            .count()
    });
    (s.sel.focus.clone(), count)
}
pub(super) fn refresh_selection(ui: &Rc<Ui>) {
    let _perf = perf_scope("leaf.refresh_selection");
    word_count::schedule(ui);
    let snapshot = {
        let Ok(mut value) = ui.current.try_borrow_mut() else {
            return;
        };
        let Some(doc) = value.as_mut() else { return };
        ui.selection_floating_objects
            .replace(Some(selection_float_state(&doc.session)));
        ui.selected_floating_image.set(
            wordcraft_gnome::drawings::selected(&doc.session)
                .is_some_and(|(_, object)| !wordcraft_gnome::drawings::is_inline(&object)),
        );
        {
            let _p = perf_scope("boundary.selection_geometry");
            selection::geometry(&mut doc.session)
        }
    };
    // Always derive this from the focus end, including repagination with an
    // unchanged selection and object selections (which have no text caret).
    let page = {
        let mut current = ui.current.borrow_mut();
        current.as_mut().and_then(|d| {
            d.session
                .layout()
                .caret_on(&d.session.sel.focus, d.session.page_hint)
                .map(|c| c.page)
        })
    };
    let mut outdated = false;
    if let Some(doc) = ui.current.borrow_mut().as_mut() {
        doc.active = page.unwrap_or(doc.active);
        outdated = !doc.painted_pages.is_empty() && doc.pages_outdated();
    }
    if outdated {
        refresh_pages(ui);
        schedule_thumbnail_refresh(ui);
    }
    update_status(ui);
    let now = ui
        .document_box
        .frame_clock()
        .map(|c| c.frame_time())
        .unwrap_or(0);
    let animate = ui.document_box.is_mapped()
        && motion::animates(&ui.document_box)
        && snapshot.highlights.is_empty()
        && ui.drag_anchor.borrow().is_none();
    ui.caret_motion
        .borrow_mut()
        .retarget(snapshot.caret.clone(), now, animate);
    *ui.selection_data.borrow_mut() = snapshot;
    start_caret_animation(ui);
    if let Some(outline) = ui.outline.borrow().as_ref() {
        outline.sync_caret();
    }
    if let Some(panel) = ui.annotations.borrow().as_ref() {
        panel.sync_caret();
    }
    refresh_overlay_layers(ui);
    ui.document_box.sync_soon(ui);
    forms::sync(ui);
    if !ui.typing.get() {
        refresh_selection_controls(ui);
        return;
    }
    // The letter is shown first; the controls follow it as soon as it is on screen.
    if ui.controls_pending.replace(true) {
        return;
    }
    let weak = Rc::downgrade(ui);
    glib::idle_add_local_once(move || {
        if let Some(ui) = weak.upgrade().filter(|u| !u.closed.get())
            && ui.controls_pending.get()
        {
            refresh_selection_controls(&ui);
        }
    });
}

/// What the toolbar and the panels show about the text at the caret.
fn refresh_selection_controls(ui: &Rc<Ui>) {
    ui.controls_pending.set(false);
    if let Some(p) = ui.table_popover.borrow().as_ref() {
        refresh_table_controls(ui, p);
    }
    if let Some(p) = ui.picture.borrow().as_ref() {
        p.refresh();
    }
    refresh_format_controls(ui);
    if let Some(style) = ui.style.borrow().as_ref() {
        style.sync_selection();
    }
    if let Some(paragraph) = ui.paragraph.borrow().as_ref() {
        paragraph.sync_selection();
    }
    if let Some(text) = ui.text_tools.borrow().as_ref() {
        text.sync_selection();
    }
    if let Some(elements) = ui.elements.borrow().as_ref() {
        elements.sync();
    }
}

/// The pages with something drawn over them because of the selection, the search or the caret's
/// place. The caret itself is drawn by the canvas.
fn overlay_pages(ui: &Rc<Ui>, doc: &mut Current) -> HashSet<usize> {
    let selection = ui.selection_data.borrow();
    let search = ui.search_highlights.borrow();
    let mut pages: HashSet<usize> = selection
        .highlights
        .iter()
        .chain(search.iter())
        .map(|r| r.page)
        .collect();
    pages.extend(ui.image_drop.borrow().as_ref().map(|p| p.rect.page));
    pages.extend(caption_cue_pages(ui, doc));
    if let Some((a, b)) = cached_toc_span(ui, &doc.session, &doc.session.sel.focus) {
        pages.extend(
            doc.session
                .layout()
                .selection_rects(&doc.session.doc, &a, &b, doc.session.page_hint)
                .into_iter()
                .map(|(page, _)| page),
        );
    }
    // Table handles, a selected drawing's frame and the fields of a form follow the caret.
    if doc.session.sel.focus.path.cell().is_some()
        || !ui.table_pointer.borrow().idle()
        || ui.picture_drag.borrow().is_some()
        || ui.reference_hover.borrow().is_some()
        || ui.caption_hover.borrow().is_some()
        || doc.session.doc.settings.protection.is_some()
        || wordcraft_gnome::drawings::selected(&doc.session).is_some()
    {
        let motion = ui.caret_motion.borrow();
        pages.extend(selection.caret.iter().map(|r| r.page));
        pages.extend(motion.position().map(|r| r.page));
    }
    pages
}

/// Whether anything may be drawn over a page.
pub(super) fn overlay_used(ui: &Rc<Ui>, page: usize) -> bool {
    let Ok(mut current) = ui.current.try_borrow_mut() else {
        return true;
    };
    let Some(doc) = current.as_mut() else {
        return false;
    };
    // These may be on any page.
    header_footer::active(&doc.session).is_some()
        || !ui.table_pointer.borrow().idle()
        || ui.picture_drag.borrow().is_some()
        || ui.reference_hover.borrow().is_some()
        || ui.caption_hover.borrow().is_some()
        || doc.session.doc.settings.protection.is_some()
        || doc.session.sel.focus.path.cell().is_some()
        || wordcraft_gnome::drawings::selected(&doc.session).is_some()
        || overlay_pages(ui, doc).contains(&page)
}

pub(super) fn refresh_overlay_layers(ui: &Rc<Ui>) {
    let Ok(mut current) = ui.current.try_borrow_mut() else {
        return;
    };
    let Some(doc) = current.as_mut() else {
        return;
    };
    let next = overlay_pages(ui, doc);
    let header = header_footer::active(&doc.session);
    let mut damaged = std::mem::replace(&mut doc.overlay_pages, next);
    damaged.extend(doc.overlay_pages.iter().copied());
    if header.is_some() || doc.overlay_header != header {
        damaged.extend(0..doc.selection_areas.len());
    }
    doc.overlay_header = header;
    for page in damaged {
        if let Some(area) = doc.selection_areas.get(page) {
            perf_count("overlay_queue", 1);
            area.queue_draw();
        }
    }
}

pub(super) fn refresh_format_controls(ui: &Rc<Ui>) {
    let _perf = perf_scope("leaf.refresh_format_controls");
    let state = selection_character(ui);
    ui.document_box.sync_format(ui, &state);
    if let Some(doc) = ui.current.borrow().as_ref() {
        ui.undo_button.set_sensitive(doc.session.can_undo());
        ui.redo_button
            .set_sensitive(doc.session.can_redo() || repeat_available(ui));
    }
    if let Some(host) = ui.host.upgrade() {
        refresh_main_actions(&host);
    }
    refresh_history_controls(ui);
    let effective = &state;
    ui.format_syncing.set(true);
    for (button, property) in [(&ui.format_bold, "bold"), (&ui.format_italic, "italic")] {
        let mixed = effective.get(property).is_some_and(|v| v.is_null());
        let active = if property == "underline" {
            effective[property].as_str().is_some_and(|s| s != "none")
        } else {
            effective[property].as_bool().unwrap_or(false)
        };
        button.set_active(active);
        button.set_inconsistent(mixed);
    }
    if !control_has_focus(&ui.font_input) {
        if let Some(font) = state["font"].as_str() {
            if ui.font_input.text() != font {
                ui.font_input.set_text(font);
            }
            ui.font_input.remove_css_class("error");
        } else {
            ui.font_input.set_text("");
            ui.font_input
                .set_placeholder_text(Some(wordcraft_gnome::t!("Mixed")));
        }
    }
    if !control_has_focus(&ui.size_input) {
        if let Some(size) = state["size"].as_f64() {
            ui.size_input.set_value(size);
        } else {
            ui.size_input.set_text("");
        }
    }
    ui.format_syncing.set(false);
    if let Some(tools) = ui.quick_tools.borrow().as_ref() {
        tools.sync(ui, &state);
    }
}

pub(super) fn pos_at_canvas(ui: &Rc<Ui>, x: f64, y: f64) -> Option<Pos> {
    let (page, pos) = inspect_canvas_point(ui, x, y)?;
    if let Some(doc) = ui.current.borrow_mut().as_mut() {
        doc.session.page_hint = page;
        doc.active = page;
    }
    Some(pos)
}

/// Passive hit inspection returns its own page without changing the edit target.
pub(super) fn inspect_canvas_point(ui: &Rc<Ui>, x: f64, y: f64) -> Option<(usize, Pos)> {
    let mut value = ui.current.try_borrow_mut().ok()?;
    let doc = value.as_mut()?;
    let (page, rect, _) = doc
        .page_frames
        .iter()
        .enumerate()
        .filter_map(|(i, frame)| {
            let rect = frame.compute_bounds(&ui.document_box)?;
            let min_x = f64::from(rect.x());
            let min_y = f64::from(rect.y());
            let max_x = min_x + f64::from(rect.width());
            let max_y = min_y + f64::from(rect.height());
            let dx = (min_x - x).max(0.0).max(x - max_x);
            let dy = (min_y - y).max(0.0).max(y - max_y);
            Some((i, rect, (dx * dx + dy * dy).sqrt()))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))?;
    let z = f64::from(doc.page_zoom(page));
    let (w, h) = doc.sizes[page];
    let px = ((x - f64::from(rect.x())) / z).clamp(0.0, f64::from(w)) as f32;
    let py = ((y - f64::from(rect.y())) / z).clamp(0.0, f64::from(h)) as f32;
    header_footer::probe(&mut doc.session, page, px, py).map(|pos| (page, pos))
}

/// The page and the place of the picture or shape under a point of the canvas.
fn drawing_at_canvas(ui: &Rc<Ui>, x: f64, y: f64) -> Option<(usize, Pos)> {
    use wordcraft_gnome::drawings;
    let mut value = ui.current.try_borrow_mut().ok()?;
    let doc = value.as_mut()?;
    let (page, r) = doc.page_frames.iter().enumerate().find_map(|(i, frame)| {
        let r = frame.compute_bounds(&ui.document_box)?;
        let inside = x >= r.x() as f64
            && y >= r.y() as f64
            && x <= (r.x() + r.width()) as f64
            && y <= (r.y() + r.height()) as f64;
        inside.then_some((i, r))
    })?;
    let z = doc.page_zoom(page) as f64;
    let point = (
        ((x - r.x() as f64) / z) as f32,
        ((y - r.y() as f64) / z) as f32,
    );
    let layout = doc.session.layout();
    drawings::at(&doc.session, &layout, page, point, drawings::BORDER).map(|pos| (page, pos))
}

fn select_drawing(ui: &Rc<Ui>, page: usize, pos: &Pos) -> bool {
    let mut value = ui.current.borrow_mut();
    let Some(doc) = value.as_mut() else {
        return false;
    };
    doc.session.page_hint = page;
    doc.active = page;
    wordcraft_gnome::drawings::select(&mut doc.session, pos).is_ok()
}

pub(super) fn select_picture_at_canvas(ui: &Rc<Ui>, x: f64, y: f64) -> bool {
    drawing_at_canvas(ui, x, y).is_some_and(|(page, pos)| select_drawing(ui, page, &pos))
}

/// With an object selected, Shift or Ctrl and a press on another selects both, and on one of
/// several leaves it out.
pub(super) fn toggle_drawing_at_canvas(ui: &Rc<Ui>, x: f64, y: f64) -> bool {
    use wordcraft_gnome::drawings;
    let Some((page, pos)) = drawing_at_canvas(ui, x, y) else {
        return false;
    };
    let mut value = ui.current.borrow_mut();
    let Some(doc) = value.as_mut() else {
        return false;
    };
    if drawings::picked(&doc.session).is_empty() {
        return false;
    }
    doc.session.page_hint = page;
    if let Err(error) = drawings::toggle(&mut doc.session, &pos) {
        ui.toasts.add_toast(toast(&error));
    }
    true
}

/// Whether the drag gesture takes a press: it is on one of several objects selected together, or
/// it adds one to them.
pub(super) fn selects_together_at(ui: &Rc<Ui>, x: f64, y: f64, held: gdk::ModifierType) -> bool {
    use wordcraft_gnome::drawings;
    let picked = {
        let current = ui.current.borrow();
        let session = current.as_ref().map(|d| &d.session);
        session.map(drawings::picked).unwrap_or_default()
    };
    let adds = held.intersects(gdk::ModifierType::SHIFT_MASK | keys::COMMAND);
    (adds && !picked.is_empty() || picked.len() > 1)
        && drawing_at_canvas(ui, x, y).is_some_and(|(_, pos)| adds || picked.contains(&pos))
}

/// Whether the object under a point is one of several selected together. It becomes the first.
pub(super) fn several_at_canvas(ui: &Rc<Ui>, x: f64, y: f64) -> bool {
    use wordcraft_gnome::drawings;
    let several = |ui: &Ui| {
        let current = ui.current.borrow();
        current
            .as_ref()
            .is_some_and(|d| drawings::several(&d.session))
    };
    if !several(ui) {
        return false;
    }
    let Some((_, pos)) = drawing_at_canvas(ui, x, y) else {
        return false;
    };
    let mut value = ui.current.borrow_mut();
    let Some(doc) = value.as_mut() else {
        return false;
    };
    let mut objects = drawings::picked(&doc.session);
    let Some(at) = objects.iter().position(|p| *p == pos) else {
        return false;
    };
    at == 0 || {
        objects.swap(0, at);
        drawings::pick(&mut doc.session, &objects).is_ok()
    }
}

/// Select the shape under a point, so one press both selects and drags it.
pub(super) fn select_shape_at_canvas(ui: &Rc<Ui>, x: f64, y: f64) -> bool {
    use wordcraft_doc::para::InlineObject;
    let Some((page, pos)) = drawing_at_canvas(ui, x, y) else {
        return false;
    };
    let shape = ui.current.borrow().as_ref().is_some_and(|doc| {
        let paragraph = doc.session.doc.para_at(&pos);
        matches!(
            paragraph.and_then(|p| p.object_at(pos.off)),
            Some(InlineObject::Shape { .. } | InlineObject::Group { .. })
        )
    });
    shape && select_drawing(ui, page, &pos)
}

/// The top of the caret or of the selected picture, in the scrolled content.
pub(super) fn caret_y(ui: &Ui) -> Option<f64> {
    let target = {
        let mut value = ui.current.try_borrow_mut().ok()?;
        let doc = value.as_mut()?;
        let layout = doc.session.layout();
        let picture = wordcraft_gnome::drawings::selected(&doc.session)
            .and_then(|(pos, _)| layout.object(&pos, doc.session.page_hint));
        picture
            .as_ref()
            .map(|p| (p.page, p.rect.y))
            .or_else(|| {
                layout
                    .caret_on(&doc.session.sel.focus, doc.session.page_hint)
                    .map(|c| (c.page, c.top))
            })
            .and_then(|(page, top)| {
                doc.page_frames
                    .get(page)
                    .and_then(|frame| frame.compute_bounds(&ui.document_box))
                    .map(|r| f64::from(r.y()) + f64::from(top * doc.page_zoom(page)))
            })
    };
    Some(target? + document_content_top(ui))
}

pub(super) fn caret_ensure_visible(ui: &Rc<Ui>) {
    if let Some(y) = caret_y(ui) {
        let adjustment = ui.scroll.vadjustment();
        let top = adjustment.value();
        let bottom = top + adjustment.page_size();
        if y < top + 24.0 {
            adjustment.set_value((y - 32.0).max(0.0));
        } else if y > bottom - 32.0 {
            adjustment.set_value((y - adjustment.page_size() + 60.0).max(0.0));
        }
    }
}

/// Page Up and Page Down: the caret moves with the view, by what the window shows.
pub(super) fn page_command(ui: &Rc<Ui>, down: bool, extend: bool) {
    ui.caret_navigation_generation
        .set(ui.caret_navigation_generation.get().wrapping_add(1));
    let adjustment = ui.scroll.vadjustment();
    // Keep a couple of lines in sight, as a reader needs.
    let shown = (adjustment.page_size() - 60.0).max(60.0);
    let result = {
        let mut value = ui.current.borrow_mut();
        value.as_mut().map(|doc| {
            let page = doc
                .session
                .layout()
                .caret_on(&doc.session.sel.focus, doc.session.page_hint)
                .map_or(0, |caret| caret.page);
            let step = (shown / f64::from(doc.page_zoom(page))) as f32;
            selection::move_view(&mut doc.session, down, step, extend)
        })
    };
    if let Some(Err(e)) = result {
        ui.toasts.add_toast(toast(&e));
    }
    let end = (adjustment.upper() - adjustment.page_size()).max(0.0);
    let to = adjustment.value() + if down { shown } else { -shown };
    adjustment.set_value(to.clamp(0.0, end));
    refresh_selection(ui);
    caret_ensure_visible(ui);
}

pub(super) fn selected_command(ui: &Rc<Ui>, action: &str, extend: bool) {
    // End at an existing line end still requests a reveal. Selection equality
    // alone cannot tell a queued zoom restoration that navigation superseded it.
    ui.caret_navigation_generation
        .set(ui.caret_navigation_generation.get().wrapping_add(1));
    let result = {
        let mut value = ui.current.borrow_mut();
        value.as_mut().map(|doc| {
            if action == "select-all" {
                selection::select_all(&mut doc.session)
            } else if action == "deselect" {
                let caret = doc.session.sel.focus.clone();
                selection::set_caret(&mut doc.session, &caret, false)
            } else {
                {
                    let _p = perf_scope("boundary.move_caret");
                    selection::move_caret(&mut doc.session, action, extend)
                }
            }
        })
    };
    if let Some(Err(e)) = result {
        ui.toasts.add_toast(toast(&e));
    }
    refresh_selection(ui);
    caret_ensure_visible(ui);
}

pub(super) fn copy_selection(ui: &Rc<Ui>) {
    context_copy(ui);
}

pub(super) fn caret_is_shown(ui: &Rc<Ui>) -> bool {
    !ui.closed.get()
        && !ui.image_drag_active.get()
        && ui.document_box.has_focus()
        && ui.host.upgrade().is_some_and(|h| {
            h.window.is_active() && selected_ui(&h).is_some_and(|u| Rc::ptr_eq(&u, ui))
        })
        && ui.selection_data.borrow().caret.is_some()
}
fn caret_blink_settings(ui: &Ui) -> (bool, i64, i64) {
    let settings = ui.document_box.settings();
    let enabled = settings.property::<bool>("gtk-enable-animations")
        && settings.property::<bool>("gtk-cursor-blink");
    let period = i64::from(settings.property::<i32>("gtk-cursor-blink-time").max(200)) * 1000;
    let timeout =
        i64::from(settings.property::<i32>("gtk-cursor-blink-timeout").max(0)) * 1_000_000;
    (enabled, period, timeout)
}
pub(super) fn caret_opacity(ui: &Ui, now: i64) -> f64 {
    let (enabled, period, timeout) = caret_blink_settings(ui);
    ui.caret_motion
        .borrow()
        .opacity(now, enabled, period, timeout)
}
pub(super) fn restart_caret(ui: &Rc<Ui>) {
    let now = ui
        .document_box
        .frame_clock()
        .map(|c| c.frame_time())
        .unwrap_or(0);
    ui.caret_motion.borrow_mut().restart_blink(now);
    start_caret_animation(ui);
}
/// The canvas draws the caret itself, above the pages. Inside a page's drawing area, each
/// frame of its fade or its glide painted that whole page again.
pub(super) fn snapshot_caret(ui: &Rc<Ui>, canvas: &gtk::Widget, snapshot: &gtk::Snapshot) {
    if !caret_is_shown(ui) {
        return;
    }
    let motion = ui.caret_motion.borrow();
    let Some(r) = motion.position() else { return };
    let Ok(current) = ui.current.try_borrow() else {
        return;
    };
    let Some((frame, z)) = current
        .as_ref()
        .and_then(|d| Some((d.page_frames.get(r.page)?, f64::from(d.page_zoom(r.page)))))
    else {
        return;
    };
    let Some(sheet) = frame.compute_bounds(canvas) else {
        return;
    };
    let now = canvas.frame_clock().map_or(0, |c| c.frame_time());
    let ink = if adw::StyleManager::default().is_dark() {
        1.0
    } else {
        0.0
    };
    let color = gdk::RGBA::new(ink, ink, ink, caret_opacity(ui, now) as f32);
    let density = f64::from(canvas.scale_factor().max(1));
    let place = |v: f64| ((v * z * density).round() / density) as f32;
    let length = |v: f64, least: f64| ((v * z * density).round().max(least) / density) as f32;
    let caret = gtk::graphene::Rect::new(
        sheet.x() + place(r.x),
        sheet.y() + place(r.y),
        length(r.width, 1.0),
        length(r.height, 2.0),
    );
    if let Some(shown) = caret.intersection(&sheet) {
        snapshot.append_color(&color, &shown);
    }
}
/// Shorter waits than this are not worth stopping the frame clock.
const STEADY_US: i64 = 40_000;

fn start_caret_animation(ui: &Rc<Ui>) {
    ui.document_box.queue_draw();
    let now = ui
        .document_box
        .frame_clock()
        .map(|c| c.frame_time())
        .unwrap_or(0);
    ui.caret_motion
        .borrow_mut()
        .set_visible(caret_is_shown(ui), now);
    let (enabled, _, timeout) = caret_blink_settings(ui);
    if !(ui.caret_motion.borrow().is_moving()
        || ui.caret_motion.borrow().blinking(now, enabled, timeout))
        || ui.caret_tick_active.replace(true)
    {
        return;
    }
    if let Some(wait) = ui.caret_wait.take() {
        wait.remove();
    }
    let weak = Rc::downgrade(ui);
    let last_alpha = Cell::new(-1.0_f64);
    ui.document_box.add_tick_callback(move |_, clock| {
        let Some(ui) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let now = clock.frame_time();
        let visible = caret_is_shown(&ui);
        let (enabled, period, timeout) = caret_blink_settings(&ui);
        let moving = {
            let mut motion = ui.caret_motion.borrow_mut();
            motion.set_visible(visible, now);
            if !enabled || !visible {
                motion.finish();
            }
            motion.advance(now);
            motion.is_moving()
        };
        let alpha = caret_opacity(&ui, now);
        if moving || (last_alpha.replace(alpha) - alpha).abs() > 0.001 {
            ui.document_box.queue_draw();
        }
        if !moving && !ui.caret_motion.borrow().blinking(now, enabled, timeout) {
            ui.caret_tick_active.set(false);
            return glib::ControlFlow::Break;
        }
        // Between fades nothing changes, and a running frame clock would hold the next letter
        // until its next tick.
        let steady = ui.caret_motion.borrow().steady_for(now, period);
        if steady < STEADY_US {
            return glib::ControlFlow::Continue;
        }
        ui.caret_tick_active.set(false);
        let weak = Rc::downgrade(&ui);
        let wait = std::time::Duration::from_micros(steady as u64);
        let next = glib::timeout_add_local_once(wait, move || {
            if let Some(ui) = weak.upgrade() {
                ui.caret_wait.set(None);
                start_caret_animation(&ui);
            }
        });
        ui.caret_wait.set(Some(next));
        glib::ControlFlow::Break
    });
}
