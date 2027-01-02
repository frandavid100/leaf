use super::*;

pub(super) fn texture(img: wordcraft_gnome::PageImage) -> gdk::MemoryTexture {
    let height = img.height.max(1);
    textures(img, height).remove(0).0
}

/// The pixels in Cairo's own order of colors. In any other, drawing without a graphics card
/// converts every pixel of the page again on each frame.
pub(super) fn cairo_pixels(mut rgba: Vec<u8>) -> Vec<u8> {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        if cfg!(target_endian = "little") {
            pixel.swap(0, 2);
        } else {
            pixel.rotate_right(1);
        }
    }
    rgba
}

/// The image in textures of at most `rows` rows, each with the row where it starts. They share
/// the image's pixels.
pub(super) fn textures(
    mut img: wordcraft_gnome::PageImage,
    rows: u32,
) -> Vec<(gdk::MemoryTexture, u32)> {
    #[cfg(target_endian = "little")]
    let format = gdk::MemoryFormat::B8g8r8a8Premultiplied;
    #[cfg(target_endian = "big")]
    let format = gdk::MemoryFormat::A8r8g8b8Premultiplied;
    img.rgba = cairo_pixels(img.rgba);
    let bytes = glib::Bytes::from_owned(img.rgba);
    let stride = img.width as usize * 4;
    (0..img.height.max(1))
        .step_by(rows.max(1) as usize)
        .map(|top| {
            let height = rows.min(img.height - top);
            let start = top as usize * stride;
            let part = glib::Bytes::from_bytes(&bytes, start..start + height as usize * stride);
            let texture =
                gdk::MemoryTexture::new(img.width as i32, height as i32, format, &part, stride);
            (texture, top)
        })
        .collect()
}

pub(super) fn document_page_picture() -> gtk::Picture {
    let image = gtk::Picture::new();
    image.set_can_shrink(false);
    image.set_content_fit(gtk::ContentFit::Fill);
    image
}

pub(super) fn update_status(ui: &Rc<Ui>) {
    if let Some(ruler) = ui.ruler.borrow().as_ref() {
        ruler.refresh();
    }
    // Un cambio de tamaño puede emitir una señal de scroll de forma reentrante.
    let Ok(mut current) = ui.current.try_borrow_mut() else {
        return;
    };
    let pages_tip = current
        .as_ref()
        .filter(|d| !d.sizes.is_empty())
        .map(|d| {
            wordcraft_gnome::i18n::interpolate(
                wordcraft_gnome::t!("Pages: {current} of {total}"),
                &[
                    ("current", (d.active.min(d.sizes.len() - 1) + 1).to_string()),
                    ("total", d.sizes.len().to_string()),
                ],
            )
        })
        .unwrap_or_else(|| wordcraft_gnome::t!("Pages").into());
    if let Some(doc) = current.as_mut() {
        if doc.fit_to_width {
            doc.zoom = doc.page_zoom(doc.active);
        }
        ui.zoom_label
            .set_text(&format!("{:.0} %", doc.page_zoom(doc.active) * 100.0));
        ui.zoom_out
            .set_sensitive(doc.zoom > viewer_layout::MIN_ZOOM);
        ui.zoom_in.set_sensitive(doc.zoom < viewer_layout::MAX_ZOOM);
        if doc.status_active != Some(doc.active) {
            if let Some(previous) = doc.status_active {
                doc.thumb_buttons[previous].remove_css_class("selected-thumb");
            }
            doc.thumb_buttons[doc.active].add_css_class("selected-thumb");
            doc.status_active = Some(doc.active);
            ui.thumbnail_reveal_pending.set(true);
            let weak = Rc::downgrade(ui);
            glib::idle_add_local_once(move || {
                if let Some(ui) = weak.upgrade().filter(|u| !u.closed.get()) {
                    reveal_active_thumbnail(&ui);
                }
            });
        }
    } else {
        ui.zoom_label.set_text("100 %");
    }
    // Updating tooltip text can synchronously query the canvas tooltip.
    drop(current);
    if ui.pages_button.tooltip_text().as_deref() != Some(pages_tip.as_str()) {
        ui.pages_button.set_tooltip_text(Some(&pages_tip));
        ui.representation.set_tooltip_text(Some(&pages_tip));
        ui.representation
            .update_property(&[gtk::accessible::Property::Description(&pages_tip)]);
        ui.pages_button
            .update_property(&[gtk::accessible::Property::Description(&pages_tip)]);
    }
}

pub(super) fn refresh_document_appearance(ui: &Rc<Ui>) {
    if adw::StyleManager::default().is_dark() {
        ui.sidebar.add_css_class("leaf-dark-document");
    } else {
        ui.sidebar.remove_css_class("leaf-dark-document");
    }
    if let Some(d) = ui.current.borrow_mut().as_mut() {
        d.painted_pages.clear();
        d.shown_pages.clear();
        for p in &d.pages {
            p.set_paintable(None::<&gdk::Paintable>);
        }
        d.painted_thumbs.clear();
        d.shown_thumbs.clear();
        for p in &d.thumbs {
            p.set_paintable(None::<&gdk::Paintable>);
        }
    }
    refresh_pages(ui);
    refresh_thumbnails(ui);
    refresh_selection(ui);
}

/// Start choices live in the sidebar and never offset page coordinates.
pub(super) fn document_content_top(_ui: &Ui) -> f64 {
    0.0
}

/// Thumbnail bounds are local to their list, below the scrolling selector.
fn thumbnail_content_top(ui: &Ui) -> f64 {
    ui.thumbnails_box
        .parent()
        .and_then(|p| ui.thumbnails_box.compute_bounds(&p))
        .map_or(0., |r| f64::from(r.y()))
}

pub(super) fn document_scroll_y(ui: &Ui) -> f64 {
    ui.scroll.vadjustment().value() - document_content_top(ui)
}

/// Viewport geometry is separate from the canonical editing/thumbnail target.
pub(super) fn viewport_page(ui: &Ui, doc: &Current) -> usize {
    doc.arrangement.page_at(
        ui.scroll.hadjustment().value() + ui.scroll.hadjustment().page_size() * 0.3,
        document_scroll_y(ui) + ui.scroll.vadjustment().page_size() * 0.3,
    )
}

/// Put a page in its picture. Where the picture has the page from before an edit, only the rows
/// that differ are drawn, and nothing when none does.
fn show_page(
    session: &mut Session,
    index: usize,
    scale: f32,
    picture: &gtk::Picture,
    size: (i32, i32),
    shown: &mut std::collections::HashMap<usize, wordcraft_gnome::ShownPage>,
) -> Result<(), String> {
    let raster = picture
        .paintable()
        .and_downcast::<page_paintable::PagePaintable>();
    let patched = raster.as_ref().filter(|raster| raster.can_patch());
    let old = shown.remove(&index).filter(|_| patched.is_some());
    let dark = adw::StyleManager::default().is_dark();
    let (now, update) =
        wordcraft_gnome::update_page_screen(session, index, scale, dark, old.as_ref())?;
    shown.insert(index, now);
    match (update, patched) {
        (PageUpdate::Same, _) => {}
        (PageUpdate::Rows(first, image), Some(raster)) => raster.patch(first, image),
        (PageUpdate::Rows(_, image) | PageUpdate::Whole(image), _) => {
            let drawing = page_paintable::Drawing::of(picture);
            let image = match &raster {
                Some(raster) => match raster.replace(image, size, drawing) {
                    Ok(()) => return Ok(()),
                    Err(image) => image,
                },
                None => image,
            };
            picture.set_paintable(Some(&page_paintable::new(image, size.0, size.1, drawing)));
        }
    }
    Ok(())
}

pub(super) fn refresh_pages(ui: &Rc<Ui>) {
    let _perf = perf_scope("leaf.refresh_pages");
    sync_raster_scale(ui);
    let adj = ui.scroll.vadjustment();
    let top = document_scroll_y(ui);
    let bottom = top + adj.page_size().max(600.0);
    let mut errors = Vec::new();
    if let Ok(mut borrowed) = ui.current.try_borrow_mut() {
        if let Some(doc) = borrowed.as_mut() {
            if doc.pages_outdated() {
                doc.edited_pages = doc.painted_pages.clone();
                doc.painted_layout = std::sync::Arc::downgrade(&doc.session.layout());
            }
            // Raster visibility never changes the editing target or active thumbnail.
            let visible = doc.arrangement.visible(top, bottom);
            let keep: HashSet<usize> = visible.iter().copied().collect();
            let old: Vec<usize> = doc.painted_pages.difference(&keep).copied().collect();
            for index in old {
                doc.pages[index].set_paintable(None::<&gdk::Paintable>);
                doc.painted_pages.remove(&index);
                doc.shown_pages.remove(&index);
            }
            for index in visible {
                if !doc.painted_pages.contains(&index) || doc.edited_pages.remove(&index) {
                    let zoom = doc.page_zoom(index);
                    let shown = (
                        (doc.sizes[index].0 * zoom).ceil() as i32,
                        (doc.sizes[index].1 * zoom).ceil() as i32,
                    );
                    let result = {
                        let _p = perf_scope("boundary.page_raster");
                        show_page(
                            &mut doc.session,
                            index,
                            zoom * doc.raster_scale as f32,
                            &doc.pages[index],
                            shown,
                            &mut doc.shown_pages,
                        )
                    };
                    match result {
                        Ok(()) => {
                            doc.painted_pages.insert(index);
                        }
                        Err(error) => {
                            doc.pages[index].set_paintable(None::<&gdk::Paintable>);
                            doc.painted_pages.remove(&index);
                            errors.push(error);
                        }
                    }
                }
            }
        }
    }
    for e in errors {
        ui.toasts.add_toast(toast(&e));
    }
    release_memory_later(ui);
    update_status(ui);
}

/// Once opening, typing, scrolling or saving have been over for a while.
pub(super) fn release_memory_later(ui: &Rc<Ui>) {
    ui.memory_release_pending.schedule(
        ui,
        std::time::Duration::from_secs(4),
        |ui| &ui.memory_release_pending,
        |ui| {
            if let Ok(current) = ui.current.try_borrow()
                && let Some(doc) = current.as_ref()
            {
                wordcraft_gnome::ShownPage::keep_only_pictures_of(
                    &doc.session.doc,
                    doc.shown_pages.values(),
                );
            }
            wordcraft_gnome::memory::release_unused();
        },
    );
}

pub(super) fn refresh_thumbnails(ui: &Rc<Ui>) {
    let _perf = perf_scope("leaf.refresh_thumbnails");
    sync_raster_scale(ui);
    if !ui.sidebar.shows_sidebar()
        || ui.sidebar_pages.visible_child_name().as_deref() != Some("navigation")
        || ui.navigation_pages.visible_child_name().as_deref() != Some("thumbnails")
    {
        return;
    }
    page_groups::refresh(ui);
    release_memory_later(ui);
    let adj = ui.thumbnails_scroll.vadjustment();
    let top = adj.value() - thumbnail_content_top(ui);
    let bottom = top + adj.page_size().max(600.0);
    if let Ok(mut borrowed) = ui.current.try_borrow_mut() {
        if let Some(doc) = borrowed.as_mut() {
            if doc.sizes.is_empty() {
                return;
            }
            let allocation = |i: usize| {
                perf_count("thumbnail_bounds", 1);
                doc.thumb_buttons[i]
                    .compute_bounds(&ui.thumbnails_box)
                    .map(|r| (r.y() as f64, (r.y() + r.height()) as f64))
                    .filter(|(start, end)| end > start && *end > 0.0)
            };
            // Newly appended GTK children can all report the same origin before
            // allocation. Treat that as an unallocated list, not every page visible.
            let allocated = match (allocation(0), allocation(doc.sizes.len() - 1)) {
                (Some(first), Some(last)) => doc.sizes.len() == 1 || last.0 >= first.1,
                _ => false,
            };
            let visible = viewer_layout::ordered_visible_range(
                doc.sizes.len(),
                top - 250.0,
                bottom + 250.0,
                |i| {
                    if allocated {
                        allocation(i).unwrap_or(doc.thumbnail_fallback[i])
                    } else {
                        doc.thumbnail_fallback[i]
                    }
                },
            );
            let old: Vec<usize> = doc
                .painted_thumbs
                .iter()
                .copied()
                .filter(|i| !visible.contains(i))
                .collect();
            for i in old {
                doc.painted_thumbs.remove(&i);
                doc.shown_thumbs.remove(&i);
                doc.thumbs[i].set_paintable(None::<&gdk::Paintable>);
            }
            for i in visible {
                if !doc.painted_thumbs.contains(&i) || doc.edited_thumbs.remove(&i) {
                    let scale = viewer_layout::thumbnail_scale(doc.sizes[i].0);
                    let shown = (
                        (doc.sizes[i].0 * scale).ceil() as i32,
                        (doc.sizes[i].1 * scale).ceil() as i32,
                    );
                    let result = {
                        let _p = perf_scope("boundary.thumbnail_raster");
                        show_page(
                            &mut doc.session,
                            i,
                            scale * doc.raster_scale as f32,
                            &doc.thumbs[i],
                            shown,
                            &mut doc.shown_thumbs,
                        )
                    };
                    if result.is_ok() {
                        doc.painted_thumbs.insert(i);
                    }
                }
            }
        }
    }
}

pub(super) fn jump_to(ui: &Rc<Ui>, index: usize) {
    {
        let mut current = ui.current.borrow_mut();
        let Some(doc) = current.as_mut() else { return };
        let layout = doc.session.layout();
        let Some(page) = layout.pages.get(index) else {
            return;
        };
        if let Some(pos) = layout.hit(
            index,
            page.body.x,
            page.body.y,
            wordcraft_doc::StoryRef::Body,
        ) {
            let _ = selection::set_caret(&mut doc.session, &pos, false);
        }
        doc.active = index;
        doc.session.page_hint = index;
    }
    refresh_selection(ui);
    if ui.sidebar.is_collapsed() {
        ui.sidebar.set_show_sidebar(false);
    }
    scroll_to_page(ui, index);
}

// A viewport refit preserves an open sidebar. Only explicit page navigation
// dismisses the collapsed overlay; background layout must not close review tools.
pub(super) fn scroll_to_page(ui: &Rc<Ui>, index: usize) {
    let target = {
        let borrowed = ui.current.borrow();
        borrowed
            .as_ref()
            .and_then(|doc| doc.arrangement.pages.get(index).map(|p| p.y))
    };
    if let Some(top) = target {
        cancel_reading_restore(ui);
        let adj = ui.scroll.vadjustment();
        let max = (adj.upper() - adj.page_size()).max(0.0);
        adj.set_value((top + document_content_top(ui) - 10.0).max(0.0).min(max));
        refresh_pages(ui);
    }
}

pub(super) fn zoom_to(ui: &Rc<Ui>, zoom: f32) {
    if let Some(doc) = ui.current.borrow_mut().as_mut() {
        doc.fit_to_width = false;
    }
    apply_zoom(ui, zoom);
}

pub(super) fn capture_reading_anchor(ui: &Ui) -> Option<viewer_layout::ReadingAnchor> {
    let value = ui.current.borrow();
    let d = value.as_ref()?;
    let identity = (d.session.document_id(), d.session.rev());
    if let Some((old, navigation, selection, anchor)) = ui.reading_anchor.borrow().as_ref() {
        if *old == identity
            && *navigation == ui.caret_navigation_generation.get()
            && *selection == d.session.sel
        {
            return Some(*anchor);
        }
    }
    viewer_layout::ReadingAnchor::capture(
        &d.arrangement,
        ui.scroll.hadjustment().value(),
        document_scroll_y(ui),
        ui.scroll.hadjustment().page_size(),
        ui.scroll.vadjustment().page_size(),
    )
}
pub(super) fn cancel_reading_restore(ui: &Ui) {
    ui.viewport_restore_generation
        .set(ui.viewport_restore_generation.get().wrapping_add(1));
    ui.reading_anchor.borrow_mut().take();
}
pub(super) fn restore_reading_anchor(ui: &Rc<Ui>, anchor: Option<viewer_layout::ReadingAnchor>) {
    let Some(anchor) = anchor else {
        return;
    };
    let Some(identity) = document_identity(ui) else {
        return;
    };
    let navigation = ui.caret_navigation_generation.get();
    let Some(selection) = ui.current.borrow().as_ref().map(|d| d.session.sel.clone()) else {
        return;
    };
    let generation = ui.viewport_restore_generation.get().wrapping_add(1);
    ui.viewport_restore_generation.set(generation);
    ui.reading_anchor
        .replace(Some((identity, navigation, selection.clone(), anchor)));
    let weak = Rc::downgrade(ui);
    let frames = Cell::new(0);
    // Tick precedes layout. Allow one allocation, then follow its final geometry.
    ui.document_box.add_tick_callback(move |_, _| {
        let Some(ui) = weak.upgrade().filter(|u| !u.closed.get()) else {
            return glib::ControlFlow::Break;
        };
        if generation != ui.viewport_restore_generation.get()
            || document_identity(&ui) != Some(identity)
        {
            return glib::ControlFlow::Break;
        }
        frames.set(frames.get() + 1);
        if frames.get() < 2 {
            return glib::ControlFlow::Continue;
        }
        let changed = ui
            .current
            .borrow()
            .as_ref()
            .is_none_or(|d| d.session.sel != selection);
        if navigation != ui.caret_navigation_generation.get() || changed {
            // An explicit newer navigation owns the viewport after allocation.
            caret_ensure_visible(&ui);
        } else {
            // The untouched Start page has no reading location. Keep its
            // browsing offset, while still repainting after native allocation.
            let position = ui.current.borrow().as_ref().and_then(|d| {
                if templates::keeps_start_state(&ui, d.session.document_id()) {
                    return None;
                }
                anchor.position(
                    &d.arrangement,
                    ui.scroll.hadjustment().page_size(),
                    ui.scroll.vadjustment().page_size(),
                )
            });
            if let Some((x, y)) = position {
                for (adjustment, value) in [
                    (ui.scroll.hadjustment(), x),
                    (ui.scroll.vadjustment(), y + document_content_top(&ui)),
                ] {
                    adjustment.set_value(value.clamp(
                        adjustment.lower(),
                        (adjustment.upper() - adjustment.page_size()).max(adjustment.lower()),
                    ));
                }
            }
            refresh_pages(&ui);
        }
        if frames.get() >= 3 {
            ui.reading_anchor.borrow_mut().take();
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}
fn apply_zoom(ui: &Rc<Ui>, zoom: f32) {
    let anchor = capture_reading_anchor(ui);
    let zoom = viewer_layout::zoom_clamped(zoom);
    if let Some(doc) = ui.current.borrow_mut().as_mut() {
        doc.zoom = zoom;
    } else {
        return;
    }
    ui.selection_zoom.set(zoom);
    layout_pages(ui);
    refresh_selection(ui);
    update_status(ui);
    restore_reading_anchor(ui, anchor);
}

pub(super) fn zoom_step(ui: &Rc<Ui>, positive: bool) {
    let value = ui.current.borrow().as_ref().map(|d| d.zoom);
    let Some(zoom) = value else { return };
    let next = if positive {
        STEPS
            .iter()
            .copied()
            .find(|&v| v > zoom + 0.005)
            .unwrap_or(2.0)
    } else {
        STEPS
            .iter()
            .copied()
            .rev()
            .find(|&v| v < zoom - 0.005)
            .unwrap_or(zoom.min(viewer_layout::MIN_ZOOM))
    };
    if next == zoom {
        return;
    }
    if let Some(doc) = ui.current.borrow_mut().as_mut() {
        doc.fit_to_width = false;
    }
    zoom_to(ui, next);
    view_modes::remember(ui);
}

pub(super) fn refit_if_needed(ui: &Rc<Ui>) {
    let fit = ui
        .current
        .try_borrow()
        .ok()
        .and_then(|s| s.as_ref().map(|d| d.fit_to_width))
        .unwrap_or(false);
    if fit {
        fit_width(ui);
    }
}

pub(super) fn viewport_width(ui: &Ui) -> f64 {
    let split = ui.sidebar.width() as f64;
    let side = if ui.sidebar.shows_sidebar() && !ui.sidebar.is_collapsed() {
        ui.sidebar
            .sidebar()
            .map(|w| w.width() as f64)
            .unwrap_or(0.0)
    } else {
        0.0
    };
    (ui.scroll.width() as f64)
        .min((split - side).max(0.0))
        .max(250.0)
}

pub(super) fn layout_pages(ui: &Rc<Ui>) {
    let width = viewport_width(ui);
    let height = f64::from(ui.viewport_height.get().max(250));
    let Ok(mut value) = ui.current.try_borrow_mut() else {
        return;
    };
    let Some(doc) = value.as_mut() else {
        return;
    };
    let scales = if doc.fit_to_width {
        viewer_layout::fit_scales(ui.fit.get(), &doc.sizes, &doc.sections, (width, height))
    } else {
        vec![doc.zoom; doc.sizes.len()]
    };
    if scales != doc.page_scales {
        for (i, picture) in doc.pages.iter().enumerate() {
            picture.set_paintable(None::<&gdk::Paintable>);
            let w = (doc.sizes[i].0 * scales[i]).ceil() as i32;
            let h = (doc.sizes[i].1 * scales[i]).ceil() as i32;
            doc.page_frames[i].set_size_request(w, h);
            picture.set_size_request(w, h);
        }
        doc.painted_pages.clear();
        doc.shown_pages.clear();
        doc.page_scales = scales;
    }
    if doc.fit_to_width {
        doc.zoom = doc.page_zoom(doc.active);
    }
    let displayed: Vec<_> = doc
        .sizes
        .iter()
        .zip(&doc.page_scales)
        .map(|(&(w, h), z)| (w * z, h * z))
        .collect();
    let width = if doc.fit_to_width {
        viewer_layout::fit_width_limit(ui.fit.get(), &displayed, width)
    } else {
        width
    };
    let next = viewer_layout::arrange_sections(&displayed, &doc.sections, 1.0, width);
    for (frame, p) in doc.page_frames.iter().zip(&next.pages) {
        ui.document_box.move_(frame, p.x, p.y);
    }
    ui.document_box
        .set_size_request(next.width.ceil() as i32, next.height.ceil() as i32);
    doc.arrangement = next;
}

/// Follow the size of the window, in the way that `Ui::fit` says.
pub(super) fn fit_width(ui: &Rc<Ui>) {
    let viewport = (
        viewport_width(ui),
        f64::from(ui.viewport_height.get().max(250)),
    );
    let zoom = {
        let mut value = ui.current.borrow_mut();
        let Some(doc) = value.as_mut() else { return };
        doc.fit_to_width = true;
        viewer_layout::fit_scales(ui.fit.get(), &doc.sizes, &doc.sections, viewport)
            .get(doc.active)
            .copied()
            .unwrap_or(1.0)
    };
    apply_zoom(ui, zoom);
}

pub(super) fn schedule_layout(ui: &Rc<Ui>) {
    if ui.layout_pending.replace(true) {
        return;
    }
    let weak = Rc::downgrade(ui);
    glib::timeout_add_local_once(std::time::Duration::from_millis(80), move || {
        let Some(ui) = weak.upgrade().filter(|u| !u.closed.get()) else {
            return;
        };
        ui.layout_pending.set(false);
        let fit = ui.current.borrow().as_ref().is_some_and(|d| d.fit_to_width);
        if fit {
            fit_width(&ui);
        } else {
            let anchor = capture_reading_anchor(&ui);
            layout_pages(&ui);
            refresh_pages(&ui);
            restore_reading_anchor(&ui, anchor);
        }
    });
}

pub(super) fn clear_canvas(canvas: &impl IsA<gtk::Fixed>) {
    let canvas: &gtk::Fixed = canvas.as_ref();
    // Tool popovers belong to the tab, not to a page. Preserve their parent
    // and native surface when rebuilding pages or replacing the document.
    let mut child = canvas.first_child();
    while let Some(w) = child {
        child = w.next_sibling();
        if !w.is::<gtk::Popover>() {
            canvas.remove(&w);
        }
    }
}

pub(super) fn opened(ui: &Rc<Ui>, mut session: Session, label: &str) {
    if !templates::keeps_start_state(ui, session.document_id()) {
        templates::dismiss(ui);
    }
    image_drop::cancel(ui);
    cancel_clipboard_read(ui);
    ui.losses.document(session.document_id());
    if ui
        .current
        .borrow()
        .as_ref()
        .map(|doc| doc.session.document_id())
        != Some(session.document_id())
    {
        ui.notices.clear();
    }
    let _perf = perf_scope("leaf.opened");
    *ui.table_pointer.borrow_mut() = TablePointer::default();
    ui.picture_drag.borrow_mut().take();
    ui.reference_hover.borrow_mut().take();
    ui.caption_hover.borrow_mut().take();
    ui.caption_cues.borrow_mut().take();
    ui.selection_rasters.borrow_mut().clear();
    wordcraft_gnome::proofing::configure(&mut session);
    if ui.closed.get() {
        return;
    }
    if !session.recovery_ready() {
        if let Err(e) = session.enable_recovery(
            wordcraft_gnome::preferences::recovery_root(),
            std::sync::Arc::new(|| {}),
        ) {
            ui.toasts
                .add_toast(toast(&wordcraft_gnome::i18n::interpolate(
                    wordcraft_gnome::t!("Recovery: {e}"),
                    &[("e", format!("{}", e))],
                )));
        }
    }
    let layout = {
        let _p = perf_scope("boundary.layout_opened");
        session.layout()
    };
    let sizes: Vec<(f32, f32)> = layout.pages.iter().map(|p| (p.w, p.h)).collect();
    if sizes.is_empty() {
        ui.toasts
            .add_toast(toast(wordcraft_gnome::t!("The document contains no pages")));
        return;
    }
    let sections: Vec<_> = layout.pages.iter().map(|page| page.section).collect();
    let zoom = 1.0;
    let arrangement = viewer_layout::arrange_sections(&sizes, &sections, zoom, viewport_width(ui));
    ui.caret_motion.borrow_mut().retarget(None, 0, false);
    ui.search_highlights.borrow_mut().clear();
    if let Some(s) = ui.search.borrow().as_ref() {
        s.schedule();
    }
    if let Some(s) = ui.outline.borrow().as_ref() {
        s.schedule();
    }
    if let Some(s) = ui.annotations.borrow().as_ref() {
        s.schedule();
    }
    clear_canvas(&ui.document_box);
    clear_box(&ui.thumbnails_box);

    let mut pages = Vec::with_capacity(sizes.len());
    let mut page_frames = Vec::with_capacity(sizes.len());
    let mut selection_areas = Vec::with_capacity(sizes.len());
    let mut thumbs = Vec::with_capacity(sizes.len());
    let mut thumb_buttons = Vec::with_capacity(sizes.len());

    for (i, &(width, height)) in sizes.iter().enumerate() {
        perf_count("page_widgets", 1);
        let picture = document_page_picture();
        picture.set_size_request(width.ceil() as i32, height.ceil() as i32);
        picture.set_halign(gtk::Align::Center);
        picture.set_margin_top(11);
        picture.set_margin_bottom(11);
        let frame = gtk::Overlay::new();
        frame.add_css_class("document-sheet");
        frame.set_overflow(gtk::Overflow::Hidden);
        frame.set_size_request(width.ceil() as i32, height.ceil() as i32);
        frame.set_halign(gtk::Align::Center);
        frame.set_valign(gtk::Align::Start);
        picture.set_margin_top(0);
        picture.set_margin_bottom(0);
        frame.set_child(Some(&picture));
        let area = PageOverlay::new(ui, i);
        area.set_can_target(false);
        area.set_halign(gtk::Align::Fill);
        area.set_valign(gtk::Align::Fill);
        {
            let data = ui.selection_data.clone();
            let search = ui.search_highlights.clone();
            let weak = Rc::downgrade(ui);
            area.set_draw_func(move |widget, cr, _, _| {
                let selection = data.borrow();
                let Some(ui_for_scale) = weak.upgrade() else {
                    return;
                };
                let z = ui_for_scale
                    .current
                    .try_borrow()
                    .ok()
                    .and_then(|c| c.as_ref().map(|d| f64::from(d.page_zoom(i))))
                    .unwrap_or(1.0);
                if let Some(ui) = weak.upgrade() {
                    if let Ok(mut value) = ui.current.try_borrow_mut() {
                        if let Some(d) = value.as_mut() {
                            if let Some(region) = header_footer::active(&d.session) {
                                let layout = d.session.layout();
                                if let Some(page) = layout.pages.get(i) {
                                    let y = if region == Region::Header {
                                        page.body.y
                                    } else {
                                        page.body.bottom()
                                    };
                                    cr.set_source_rgba(0.4, 0.5, 0.7, 0.7);
                                    cr.set_line_width(1.0);
                                    cr.set_dash(&[4.0, 4.0], 0.0);
                                    cr.move_to(0.0, y as f64 * z);
                                    cr.line_to(page.w as f64 * z, y as f64 * z);
                                    let _ = cr.stroke();
                                    cr.set_dash(&[], 0.0);
                                }
                            }
                        }
                    }
                }
                for r in search.borrow().iter().filter(|r| r.page == i) {
                    cr.set_source_rgba(0.94, 0.57, 0.12, 0.35);
                    cr.rectangle(r.x * z, r.y * z, r.width * z, r.height * z);
                    let _ = cr.fill();
                }
                if let Some(ui) = weak.upgrade() {
                    forms::paint(&ui, cr, i, z);
                    paint_caption_cue(&ui, widget, cr, i, z);
                    paint_reference_cue(&ui, widget, cr, i, z);
                    paint_selection(&ui, widget, cr, i, z, &selection.highlights);
                    paint_table_pointer(&ui, widget, cr, i, z);
                    paint_picture_frame(&ui, cr, i, z);
                    image_drop::paint(&ui, cr, i, z);
                }
            });
        }
        frame.add_overlay(&area);
        let position = &arrangement.pages[i];
        ui.document_box.put(&frame, position.x, position.y);
        pages.push(picture);
        page_frames.push(frame);
        selection_areas.push(area.upcast());

        let thumb_scale = viewer_layout::thumbnail_scale(width);
        let thumb = gtk::Picture::new();
        thumb.set_can_shrink(false);
        thumb.set_content_fit(gtk::ContentFit::Fill);
        thumb.set_halign(gtk::Align::Center);
        thumb.set_hexpand(false);
        thumb.set_vexpand(false);
        thumb.set_size_request(
            (width * thumb_scale).ceil() as i32,
            (height * thumb_scale).ceil() as i32,
        );
        thumb.add_css_class("thumbnail-sheet");
        thumb.set_overflow(gtk::Overflow::Hidden);
        let number = gtk::Label::new(Some(&wordcraft_gnome::i18n::interpolate(
            wordcraft_gnome::t!("{current} of {total}"),
            &[
                ("current", (i + 1).to_string()),
                ("total", sizes.len().to_string()),
            ],
        )));
        number.add_css_class("dim-label");
        let content = gtk::Box::new(gtk::Orientation::Vertical, 5);
        content.set_halign(gtk::Align::Center);
        content.set_vexpand(false);
        let button = gtk::Button::new();
        button.add_css_class("flat");
        button.add_css_class("thumbnail-button");
        button.set_halign(gtk::Align::Center);
        button.set_valign(gtk::Align::Start);
        button.set_vexpand(false);
        thumb.set_valign(gtk::Align::Center);
        content.append(&thumb);
        content.append(&number);
        button.set_child(Some(&content));
        button.set_margin_top(6);
        button.set_margin_bottom(10);
        {
            let ui = ui.clone();
            button.connect_clicked(glib::clone!(
                #[weak]
                ui,
                move |_| jump_to(&ui, i)
            ));
        }
        ui.thumbnails_box.append(&button);
        thumbs.push(thumb);
        thumb_buttons.push(button);
    }

    let mut offset = 12.0;
    let thumbnail_fallback = sizes
        .iter()
        .map(|&(w, h)| {
            let height =
                (f64::from(h) * f64::from(viewer_layout::thumbnail_scale(w))).ceil() + 46.0;
            let bounds = (offset, offset + height);
            offset += height;
            bounds
        })
        .collect();
    ui.current.replace(Some(Current {
        page_scales: vec![zoom; sizes.len()],
        session,
        sizes,
        sections,
        arrangement,
        zoom,
        fit_to_width: true,
        pages,
        page_frames,
        selection_areas,
        thumbs,
        thumb_buttons,
        raster_scale: 0,
        painted_pages: HashSet::new(),
        shown_pages: std::collections::HashMap::new(),
        edited_pages: HashSet::new(),
        painted_layout: std::sync::Weak::new(),
        shown_thumbs: std::collections::HashMap::new(),
        edited_thumbs: HashSet::new(),
        painted_thumbs: HashSet::new(),
        overlay_pages: HashSet::new(),
        overlay_header: None,
        thumbnail_fallback,
        page_groups: Default::default(),
        active: 0,
        status_active: None,
    }));
    // Invalidate after installing the new session, never against the old tab's
    // document. The debounced scan also runs while Navigation is displayed.
    if let Some(s) = ui.spelling.borrow().as_ref() {
        s.invalidate();
    }
    *ui.drag_anchor.borrow_mut() = None;
    ui.selection_zoom.set(zoom);
    ui.document_name.replace(label.to_owned());
    ui.dirty.set(false);
    sync_tab(ui);
    ui.save_path.replace(None);
    ui.source_path.replace(
        ui.current
            .borrow()
            .as_ref()
            .and_then(|d| d.session.path.clone()),
    );

    if let Some(a) = ui.adaptive.borrow().as_ref() {
        a.sync_width(ui.viewport_width.get());
    }
    ui.stack.set_visible_child_name("pages");
    layout_pages(ui);
    ui.scroll.vadjustment().set_value(0.0);
    ui.thumbnails_scroll.vadjustment().set_value(0.0);
    if let Some(outline) = ui.outline.borrow().as_ref() {
        outline.document_opened();
    }
    update_status(ui);
    refresh_pages(ui);
    refresh_thumbnails(ui);
    refresh_selection(ui);
    let weak = Rc::downgrade(ui);
    glib::idle_add_local_once(move || {
        let Some(ui) = weak.upgrade().filter(|u| !u.closed.get()) else {
            return;
        };
        refresh_pages(&ui);
        refresh_thumbnails(&ui);
    });
    font_install::opened(ui);
}

pub(super) fn schedule_thumbnail_refresh(ui: &Rc<Ui>) {
    ui.thumbnail_refresh_pending.schedule(
        ui,
        std::time::Duration::from_millis(400),
        |ui| &ui.thumbnail_refresh_pending,
        |ui| {
            if ui.closed.get() {
                return;
            }
            if let Some(doc) = ui.current.borrow_mut().as_mut() {
                doc.edited_thumbs = doc.painted_thumbs.clone();
            }
            refresh_thumbnails(ui);
        },
    );
}

/// Only called for an active-page change or when the Pages panel is revealed.
/// Ordinary sidebar browsing and redraws never snap back to this entry.
pub(super) fn reveal_active_thumbnail(ui: &Rc<Ui>) {
    if !ui.sidebar.shows_sidebar()
        || ui.sidebar_pages.visible_child_name().as_deref() != Some("navigation")
        || ui.navigation_pages.visible_child_name().as_deref() != Some("thumbnails")
    {
        return;
    }
    ui.thumbnail_reveal_pending.set(false);
    reveal_active_thumbnail_now(ui);
    let target = ui
        .current
        .borrow()
        .as_ref()
        .map(|d| (d.session.document_id(), d.active));
    let weak = Rc::downgrade(ui);
    let frames = Cell::new(0);
    // The selected CSS border and lazy paintable can change allocation after
    // the idle callback. Follow only this active-page event through layout;
    // ordinary redraws/manual browsing never schedule this correction.
    ui.thumbnails_box.add_tick_callback(move |_, _| {
        let Some(ui) = weak.upgrade().filter(|u| !u.closed.get()) else {
            return glib::ControlFlow::Break;
        };
        let current = ui
            .current
            .borrow()
            .as_ref()
            .map(|d| (d.session.document_id(), d.active));
        if current != target || !ui.sidebar.shows_sidebar() {
            return glib::ControlFlow::Break;
        }
        reveal_active_thumbnail_now(&ui);
        frames.set(frames.get() + 1);
        if frames.get() >= 2 {
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}

fn reveal_active_thumbnail_now(ui: &Rc<Ui>) {
    if !ui.sidebar.shows_sidebar()
        || ui.sidebar_pages.visible_child_name().as_deref() != Some("navigation")
        || ui.navigation_pages.visible_child_name().as_deref() != Some("thumbnails")
    {
        return;
    }
    let target = ui.current.try_borrow().ok().and_then(|c| {
        let d = c.as_ref()?;
        d.thumb_buttons
            .get(d.active)?
            .compute_bounds(&ui.thumbnails_box)
    });
    if let Some(r) = target {
        let a = ui.thumbnails_scroll.vadjustment();
        let offset = thumbnail_content_top(ui);
        let top = r.y() as f64 + offset;
        let bottom = (r.y() + r.height()) as f64 + offset;
        let value = if top < a.value() {
            top
        } else if bottom > a.value() + a.page_size() {
            bottom - a.page_size()
        } else {
            return;
        };
        a.set_value(value.clamp(a.lower(), (a.upper() - a.page_size()).max(a.lower())));
    }
}
