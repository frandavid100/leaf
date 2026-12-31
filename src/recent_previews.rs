//! Small pictures of the first page of the recent documents, for the Home panel.
//!
//! They are written when a document is opened or saved, so showing them never opens a document.
//! Each file is named by its caller and only the user can read it. An empty file means that the
//! document has a password: nothing of its content is kept.
use crate::PageImage;
use std::{
    collections::{HashMap, HashSet},
    io::Write,
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};
use wordcraft_doc::Document;
use wordcraft_engine::layout::Page;

/// Twice the width they are shown at, for dense screens.
const WIDTH: f32 = 336.0;

/// GTK's list may not have yet a document that has just been written.
const FRESH: Duration = Duration::from_secs(10);

/// The last picture asked for each document. One that is still being drawn when a password is
/// set, the document is saved again or the list is cleared must not be written afterwards.
static ASKED: Mutex<Option<(u64, HashMap<String, u64>)>> = Mutex::new(None);

fn asked() -> MutexGuard<'static, Option<(u64, HashMap<String, u64>)>> {
    ASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Ask for the picture of a document, which [`store`] writes if nothing replaces it meanwhile.
pub fn ask(name: &str) -> u64 {
    let mut asked = asked();
    let (last, names) = asked.get_or_insert_default();
    *last += 1;
    names.insert(name.to_owned(), *last);
    *last
}

/// Draw the top of a page, at most one and a half times as tall as wide.
pub fn draw(doc: &Document, page: &Page) -> Option<PageImage> {
    // A little less, or rounding gives some papers, such as Letter, one pixel more.
    let scale = WIDTH * 0.99995 / page.w.max(1.0);
    if !scale.is_finite() || page.h * scale > 20.0 * WIDTH {
        return None;
    }
    let output = wordcraft_render::render_page(doc, page, scale, &Default::default());
    let height = output.height.min((WIDTH * 1.5) as u32);
    let mut rgba = output.pixels;
    rgba.truncate(output.width as usize * height as usize * 4);
    (!rgba.is_empty()).then_some(PageImage {
        width: output.width,
        height,
        rgba,
        total_pages: 1,
    })
}

/// Write the picture that was asked for, if it is still wanted.
pub fn store(folder: &Path, name: &str, request: u64, picture: &[u8]) -> std::io::Result<()> {
    let asked = asked();
    if asked.as_ref().and_then(|(_, names)| names.get(name)) != Some(&request) {
        return Ok(());
    }
    write(&folder.join(name), picture)
}

/// The document has a password: remove its picture and remember only that.
pub fn lock(folder: &Path, name: &str) {
    let request = ask(name);
    if store(folder, name, request, &[]).is_err() {
        let _ = std::fs::remove_file(folder.join(name));
    }
}

/// The document has another name now.
pub fn rename(folder: &Path, old: &str, new: &str) {
    ask(old);
    ask(new);
    let _asked = asked();
    let _ = std::fs::rename(folder.join(old), folder.join(new));
}

/// Remove the pictures of documents that are no longer in the list.
pub fn prune(folder: &Path, listed: &HashSet<String>) {
    if listed.is_empty() {
        return clear(folder);
    }
    let _asked = asked();
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let fresh = file
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|then| then.elapsed().is_ok_and(|age| age < FRESH));
        if !fresh && !listed.contains(&*file.file_name().to_string_lossy()) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

pub fn clear(folder: &Path) {
    let mut asked = asked();
    if let Some((_, names)) = asked.as_mut() {
        names.clear();
    }
    let _ = std::fs::remove_dir_all(folder);
}

fn write(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = target.parent() {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(folder)?;
    }
    // In one step: a file cut short would look like a protected document.
    let temporary = target.with_extension(format!("{}.tmp", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&temporary)?.write_all(bytes)?;
    std::fs::rename(temporary, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(std::path::PathBuf);
    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("leaf-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            Self(path)
        }
        fn read(&self, name: &str) -> Option<Vec<u8>> {
            std::fs::read(self.0.join(name)).ok()
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    // One test: what was asked for is common to the whole process.
    #[test]
    fn a_picture_that_is_no_longer_wanted_is_never_left_on_disk() {
        let folder = Folder::new("recent-previews");
        let at = &folder.0;
        store(at, "a", ask("a"), b"page").unwrap();
        assert_eq!(folder.read("a").unwrap(), b"page");
        #[cfg(unix)]
        for (path, mode) in [(at.clone(), 0o700), (at.join("a"), 0o600)] {
            use std::os::unix::fs::PermissionsExt;
            let found = std::fs::metadata(path).unwrap().permissions().mode();
            assert_eq!(found & 0o777, mode);
        }

        // Still being drawn when the password is saved.
        let late = ask("a");
        lock(at, "a");
        store(at, "a", late, b"page").unwrap();
        assert_eq!(folder.read("a").unwrap(), b"");
        // And when the password is removed the page comes back.
        store(at, "a", ask("a"), b"page").unwrap();
        assert_eq!(folder.read("a").unwrap(), b"page");

        rename(at, "a", "b");
        assert_eq!((folder.read("a"), folder.read("b").is_some()), (None, true));

        // Out of the list, but only once GTK has had time to add it.
        let listed = HashSet::from(["c".to_owned()]);
        prune(at, &listed);
        assert!(folder.read("b").is_some());
        let old = std::time::SystemTime::now() - 2 * FRESH;
        let file = std::fs::File::options()
            .write(true)
            .open(at.join("b"))
            .unwrap();
        file.set_modified(old).unwrap();
        prune(at, &listed);
        assert!(folder.read("b").is_none());

        let late = ask("d");
        store(at, "e", ask("e"), b"page").unwrap();
        clear(at);
        store(at, "d", late, b"page").unwrap();
        assert!(!at.exists());
    }

    #[test]
    fn pictures_have_one_width_and_a_limited_height() {
        let mut session = wordcraft_engine::Session::new(Document::from_text("Hello"));
        let layout = session.layout();
        let mut page = (*layout.pages[0]).clone();
        let image = draw(&session.doc, &page).unwrap();
        assert_eq!(image.width, 336);
        assert!((430..=480).contains(&image.height), "{}", image.height);
        page.w = 612.0;
        assert_eq!(draw(&session.doc, &page).unwrap().width, 336);
        page.h *= 3.0;
        let tall = draw(&session.doc, &page).unwrap();
        assert_eq!((tall.width, tall.height), (336, 504));
        assert_eq!(tall.rgba.len(), 336 * 504 * 4);
    }
}
