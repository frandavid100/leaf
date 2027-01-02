//! Write files where there is no path, such as a server opened from GNOME's file chooser.
use super::*;

/// [`wordcraft_gnome::saving::replace_file`] for a place with no path, such as a server that GNOME has not mounted as a
/// folder. GIO's own way to replace a file there empties it first, and a full disk leaves it so.
pub(super) fn replace_on_server(file: &gio::File, bytes: &[u8]) -> Result<(), String> {
    use gio::{Cancellable, FileCopyFlags, FileCreateFlags, FileQueryInfoFlags};
    const MODE: &str = "unix::mode";
    let none = None::<&Cancellable>;
    let create = |file: &gio::File| {
        let out = file.create(FileCreateFlags::NONE, none)?;
        let written = match out.write_all(bytes, none) {
            Ok((_, None)) => out.close(none),
            Ok((_, Some(error))) | Err(error) => Err(error),
        };
        if written.is_err() {
            let _ = out.close(none);
            let _ = file.delete(none);
        }
        written
    };
    let text = |error: glib::Error| error.message().to_owned();
    match create(file) {
        Err(error) if error.matches(gio::IOErrorEnum::Exists) => {}
        other => return other.map_err(text),
    }
    let folder = file.parent().ok_or_else(|| file.uri().to_string())?;
    let name = format!(
        ".leaf-save-{}-{}.tmp",
        std::process::id(),
        glib::real_time()
    );
    let draft = folder.child(&name);
    create(&draft).map_err(text)?;
    // Servers that keep no modes refuse it, and lose nothing by it.
    if let Ok(info) = file.query_info(MODE, FileQueryInfoFlags::NONE, none) {
        if info.has_attribute(MODE) {
            let mode = info.attribute_uint32(MODE) & 0o7777;
            let _ = draft.set_attribute_uint32(MODE, mode, FileQueryInfoFlags::NONE, none);
        }
    }
    let flags = FileCopyFlags::OVERWRITE | FileCopyFlags::NO_FALLBACK_FOR_MOVE;
    draft.move_(file, flags, none, None).map_err(|error| {
        // Some servers remove the old file before they move the new one, then the only whole copy.
        if file.query_exists(none) {
            let _ = draft.delete(none);
            text(error)
        } else {
            format!("{} ({name})", error.message())
        }
    })
}
