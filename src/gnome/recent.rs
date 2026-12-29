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
        });
        fill(&menu);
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
