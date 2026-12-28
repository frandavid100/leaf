//! Recently used documents, kept in GTK's own list for this user.
use super::*;

const APP_NAME: &str = "Leaf";
fn documents() -> Vec<gtk::RecentInfo> {
    let mut items: Vec<_> = gtk::RecentManager::default()
        .items()
        .into_iter()
        .filter(|item| item.has_application(APP_NAME))
        .collect();
    items.sort_by_key(|item| std::cmp::Reverse(item.modified().to_unix()));
    items
}

/// Leaf's own recent documents that still exist, the newest first.
pub(super) fn files() -> Vec<(String, PathBuf)> {
    documents()
        .into_iter()
        .filter(|item| item.exists())
        .filter_map(|item| {
            let uri = item.uri();
            let path = gio::File::for_uri(&uri).path()?;
            Some((uri.into(), path))
        })
        .collect()
}

pub(super) fn remember(path: &Path) {
    let is = |ext: &str| {
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    };
    let data = gtk::RecentData::new(
        None,
        None,
        if is("odt") {
            "application/vnd.oasis.opendocument.text"
        } else if is("doc") {
            "application/msword"
        } else if is("txt") {
            "text/plain"
        } else if is("rtf") {
            "application/rtf"
        } else if is("md") || is("markdown") {
            "text/markdown"
        } else if is("html") || is("htm") {
            "text/html"
        } else {
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        },
        APP_NAME,
        "leaf %u",
        &[],
        false,
    );
    gtk::RecentManager::default().add_full(&gio::File::for_path(path).uri(), &data);
}

/// Only Leaf's own entries: the list belongs to every application.
pub(super) fn clear() {
    wordcraft_gnome::places::forget_all();
    let manager = gtk::RecentManager::default();
    for item in documents() {
        let _ = manager.remove_item(&item.uri());
    }
}

pub(super) fn install(host: &Rc<Workspace>) {
    let open = gio::SimpleAction::new("open-recent", Some(glib::VariantTy::STRING));
    let weak = Rc::downgrade(host);
    open.connect_activate(move |_, uri| {
        let Some(host) = weak
            .upgrade()
            .filter(|h| h.window.visible_dialog().is_none())
        else {
            return;
        };
        if let Some(path) = uri
            .and_then(|v| v.str())
            .and_then(|uri| gio::File::for_uri(uri).path())
        {
            open_path(&host, &path);
        }
    });
    host.window.add_action(&open);
    window_action(host, "clear-recent", |_| clear());
}
