//! Store pictures with only the detail that their size on the page needs.
use super::*;
use gtk::gdk_pixbuf::{InterpType, Pixbuf, PixbufLoader};

/// A smaller file for the picture, or `None` when it would not be smaller.
fn smaller(bytes: &[u8], scale: f32) -> Option<(Vec<u8>, &'static str)> {
    let loader = PixbufLoader::new();
    let written = loader.write(bytes);
    let closed = loader.close();
    written.and(closed).ok()?;
    let picture = loader.pixbuf()?;
    // The orientation tag of a photograph would be lost with the new file.
    if picture.option("orientation").is_some_and(|o| o != "1") {
        return None;
    }
    let size = |pixels: i32| ((pixels as f32 * scale).round() as i32).max(1);
    let (width, height) = (size(picture.width()), size(picture.height()));
    let small = picture.scale_simple(width, height, InterpType::Hyper)?;
    let opaque = !small.has_alpha() || small.read_pixel_bytes().chunks(4).all(|p| p[3] == 255);
    // Photographs stay JPEG. Drawings and screenshots keep their sharp edges as PNG.
    let (new, extension) = if bytes.starts_with(b"\xff\xd8") && opaque {
        let new = without_alpha(&small)?.save_to_bufferv("jpeg", &[("quality", "88")]);
        (new.ok()?, "jpg")
    } else {
        let new = small.save_to_bufferv("png", &[("compression", "9")]);
        (new.ok()?, "png")
    };
    (new.len() < bytes.len()).then_some((new, extension))
}

fn without_alpha(picture: &Pixbuf) -> Option<Pixbuf> {
    if !picture.has_alpha() {
        return Some(picture.clone());
    }
    picture.composite_color_simple(
        picture.width(),
        picture.height(),
        InterpType::Nearest,
        255,
        8,
        0xffffff,
        0xffffff,
    )
}

fn reduce(ui: &Rc<Ui>) {
    let work: Vec<_> = match ui.current.borrow().as_ref() {
        Some(doc) => pictures::oversized(&doc.session)
            .into_iter()
            .filter_map(|(key, scale)| {
                let bytes = doc.session.doc.media.get(&key)?.clone();
                Some((key, bytes, scale))
            })
            .collect(),
        None => return,
    };
    let identity = document_identity(ui).map(|(id, _)| id);
    let weak = Rc::downgrade(ui);
    let Some(host) = ui.host.upgrade() else {
        return;
    };
    let task = progress::Task::start(&host, wordcraft_gnome::t!("Reducing pictures…"));
    let (cancelled, progress) = (task.cancelled(), task.progress());
    // Large photographs take a while, and the window must keep responding.
    glib::spawn_future_local(async move {
        let done = gio::spawn_blocking(move || {
            use std::sync::atomic::Ordering;
            let mut saved = 0;
            let mut files = Vec::new();
            let total = work.len();
            for (index, (key, bytes, scale)) in work.into_iter().enumerate() {
                if cancelled.load(Ordering::Acquire) {
                    break;
                }
                progress.store((index * 1000 / total) as u32, Ordering::Release);
                if let Some((new, extension)) = smaller(&bytes, scale) {
                    saved += bytes.len() - new.len();
                    files.push((key, new, extension));
                }
            }
            (saved, files)
        });
        let done = done.await;
        if task.finish() {
            return;
        }
        let Ok((saved, files)) = done else { return };
        if let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get())
            && document_identity(&ui).map(|(id, _)| id) == identity
        {
            finish(&ui, saved, files);
        }
    });
}

fn finish(ui: &Rc<Ui>, saved: usize, files: Vec<(String, Vec<u8>, &'static str)>) {
    let count = files.len();
    let text = if count == 0 {
        wordcraft_gnome::t!("The images already have the size they need").to_owned()
    } else if tools_change(ui, |s| pictures::exchange_files(s, files)) {
        let text = wordcraft_gnome::i18n::interpolate(
            wordcraft_gnome::t!("Images reduced: {count}. Space saved: {size}"),
            &[
                ("count", count.to_string()),
                ("size", glib::format_size(saved as u64).to_string()),
            ],
        );
        offer_undo(ui, &text);
        return;
    } else {
        return;
    };
    ui.toasts.add_toast(toast(&text));
}

pub(super) fn install(host: &Rc<Workspace>) {
    window_action(host, "reduce-pictures", |h| {
        if let Some(ui) = selected_ui(h) {
            reduce(&ui);
        }
    });
}
