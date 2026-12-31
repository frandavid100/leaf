//! The first page of each recent document, kept in the cache so Home never opens one.
use super::*;
use std::time::SystemTime;
use wordcraft_gnome::recent_previews as kept;

pub(super) enum Preview {
    Page(wordcraft_gnome::PageImage),
    Locked,
}

fn folder() -> PathBuf {
    glib::user_cache_dir().join("leaf/recent")
}

fn name(uri: &str) -> String {
    let sum = glib::compute_checksum_for_string(glib::ChecksumType::Sha256, uri);
    format!("{}.png", sum.unwrap_or_default())
}

fn name_of(path: &Path) -> String {
    name(&gio::File::for_path(path).uri())
}

/// The document was opened from this file or saved in it. Its first page is already laid out;
/// drawing and writing it wait until the window is idle and are done apart.
pub(super) fn keep(session: &mut Session, path: &Path) {
    let name = name_of(path);
    if session.password.is_some() {
        kept::lock(&folder(), &name);
        glib::idle_add_local_once(templates::refresh_history);
        return;
    }
    let Some(page) = session.layout().pages.first().cloned() else {
        return;
    };
    let document = session.doc.clone();
    let request = kept::ask(&name);
    // Closing the last window right after saving still leaves the picture written.
    let hold = gio::Application::default().map(|app| app.hold());
    let work = async move {
        let done = gio::spawn_blocking(move || {
            let image = kept::draw(&document, &page)?;
            drop(document);
            let stride = image.width as usize * 4;
            let png = gdk::MemoryTexture::new(
                image.width as i32,
                image.height as i32,
                gdk::MemoryFormat::R8g8b8a8Premultiplied,
                &glib::Bytes::from_owned(image.rgba),
                stride,
            )
            .save_to_png_bytes();
            kept::store(&folder(), &name, request, &png)
                .inspect_err(|error| eprintln!("Leaf: recent document preview: {error}"))
                .ok()
        })
        .await;
        if let Ok(Some(())) = done {
            templates::refresh_history();
        }
        drop(hold);
    };
    glib::MainContext::default().spawn_local_with_priority(glib::Priority::LOW, work);
}

pub(super) fn rename(from: &Path, to: &Path) {
    kept::rename(&folder(), &name_of(from), &name_of(to));
}

/// Runs in a worker.
pub(super) fn prune(listed: &[String]) {
    kept::prune(&folder(), &listed.iter().map(|uri| name(uri)).collect());
}

pub(super) fn clear() {
    kept::clear(&folder());
}

/// When its picture was written, to know if a newer one has to be shown.
pub(super) fn stamp(uri: &str) -> Option<SystemTime> {
    let file = std::fs::metadata(folder().join(name(uri))).ok()?;
    file.modified().ok()
}

/// Runs in a worker.
pub(super) fn load(uri: &str) -> Option<Preview> {
    let bytes = std::fs::read(folder().join(name(uri))).ok()?;
    if bytes.is_empty() {
        return Some(Preview::Locked);
    }
    let texture = gdk::Texture::from_bytes(&glib::Bytes::from_owned(bytes)).ok()?;
    let mut reader = gdk::TextureDownloader::new(&texture);
    reader.set_format(gdk::MemoryFormat::R8g8b8a8Premultiplied);
    let (rgba, stride) = reader.download_bytes();
    let (width, height) = (texture.width() as u32, texture.height() as u32);
    if stride != width as usize * 4 {
        return None;
    }
    Some(Preview::Page(wordcraft_gnome::PageImage {
        width,
        height,
        rgba: rgba.to_vec(),
        total_pages: 1,
    }))
}
