//! Recently used documents, kept in GTK's own list for this user.
use super::*;

const APP_NAME: &str = "Leaf";
const LIMIT: usize = 10;

thread_local! {
    // Every window shows the same list, so they all share one menu.
    static MENU: gio::Menu = {
        let menu = gio::Menu::new();
        let weak = menu.downgrade();
        gtk::RecentManager::default().connect_changed(move |_| {
            if let Some(menu) = weak.upgrade() {
                fill(&menu);
            }
            tidy_previews();
            templates::refresh_history();
        });
        fill(&menu);
        tidy_previews();
        menu
    };
}

pub(super) fn menu() -> gio::Menu {
    MENU.with(Clone::clone)
}

fn documents() -> Vec<gtk::RecentInfo> {
    let mut items: Vec<_> = gtk::RecentManager::default()
        .items()
        .into_iter()
        .filter(|item| item.has_application(APP_NAME))
        .collect();
    items.sort_by_key(|item| std::cmp::Reverse(item.modified().to_unix()));
    items
}

/// A document that Home shows.
pub(super) struct Entry {
    pub uri: String,
    pub name: String,
    /// Where it is, if known.
    pub folder: Option<String>,
}

/// The documents for [`entries`], from the most recent one.
pub(super) fn listed() -> Vec<String> {
    let uris = documents().into_iter().map(|item| item.uri().into());
    uris.collect()
}

/// The same documents as the menu. Runs in a worker, as a file may be on a slow disk.
pub(super) fn entries(listed: &[String]) -> Vec<Entry> {
    let there = listed.iter().filter_map(|uri| {
        let path = gio::File::for_uri(uri).path().filter(|p| p.is_file())?;
        Some(Entry {
            uri: uri.clone(),
            name: path.file_name()?.to_string_lossy().into_owned(),
            folder: folder_name(&path),
        })
    });
    there.take(LIMIT).collect()
}

/// The portal gives each file a path of its own and says the real one in an attribute. Older
/// portals do not, and then the folder is not known.
fn folder_name(path: &Path) -> Option<String> {
    const REAL: &str = "xattr::document-portal.host-path";
    let real = gio::File::for_path(path)
        .query_info(REAL, gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE)
        .ok()
        .and_then(|info| info.attribute_as_string(REAL));
    let real = match real {
        Some(real) => PathBuf::from(real.trim_end_matches("\\x00")),
        None if in_document_portal(path) => return None,
        None => path.to_path_buf(),
    };
    let folder = real.parent()?;
    if folder == glib::home_dir() {
        return Some(wordcraft_gnome::t!("Home Folder").into());
    }
    Some(folder.file_name()?.to_string_lossy().into_owned())
}

fn tidy_previews() {
    let listed = listed();
    drop(gio::spawn_blocking(move || recent_previews::prune(&listed)));
}

fn fill(menu: &gio::Menu) {
    menu.remove_all();
    let files: Vec<_> = documents()
        .into_iter()
        .filter(|item| item.exists())
        .take(LIMIT)
        .filter_map(|item| Some((item.uri(), gio::File::for_uri(&item.uri()).path()?)))
        .collect();
    let name = |path: &Path| {
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let list = gio::Menu::new();
    if files.is_empty() {
        // The action does not exist, so the entry is only a disabled notice.
        list.append(
            Some(wordcraft_gnome::t!("No Recent Documents")),
            Some("win.no-recent"),
        );
    }
    for (uri, path) in &files {
        let mut label = name(path);
        let repeated = files.iter().filter(|(_, p)| name(p) == label).count() > 1;
        if repeated && let Some(folder) = path.parent() {
            label = format!("{label} — {}", name(folder));
        }
        // Menus read a single underscore as an access key.
        let item = gio::MenuItem::new(Some(&label.replace('_', "__")), None);
        item.set_action_and_target_value(Some("win.open-recent"), Some(&uri.to_variant()));
        list.append_item(&item);
    }
    menu.append_section(None, &list);
    let closed = gio::Menu::new();
    menu_item(
        &closed,
        wordcraft_gnome::t!("Reopen Closed Tab"),
        "reopen-tab",
        Some("<Control><Shift>t"),
    );
    menu.append_section(None, &closed);
    if !files.is_empty() {
        let clear = gio::Menu::new();
        clear.append(
            Some(wordcraft_gnome::t!("Clear Recent Documents")),
            Some("win.clear-recent"),
        );
        menu.append_section(None, &clear);
    }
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
    wordcraft_gnome::conversations::forget_all();
    recent_previews::clear();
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
