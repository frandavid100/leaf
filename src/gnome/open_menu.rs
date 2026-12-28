//! The Open button of the header: recent documents, a search among them and the file dialog.
use super::*;
use wordcraft_gnome::t;

const LIMIT: usize = 30;

pub(super) struct OpenMenu {
    pub(super) button: gtk::MenuButton,
    search: gtk::SearchEntry,
    list: gtk::ListBox,
    pages: gtk::Stack,
    empty: gtk::Label,
    shown: RefCell<Vec<(String, PathBuf)>>,
    clear: gtk::Button,
}

impl OpenMenu {
    pub(super) fn new() -> Self {
        let button = gtk::MenuButton::new();
        button.set_widget_name("open-menu");
        button.set_tooltip_text(Some(t!("Open Document (Ctrl+O)")));
        let search = gtk::SearchEntry::new();
        search.set_widget_name("open-search");
        search.set_placeholder_text(Some(t!("Search Documents")));
        search.set_hexpand(true);
        accessible_name(&search, t!("Search Documents"));
        let files = gtk::Button::from_icon_name("document-open-symbolic");
        files.set_widget_name("open-files");
        files.set_tooltip_text(Some(t!("Open File…")));
        files.set_action_name(Some("win.open"));
        accessible_name(&files, t!("Open File…"));
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        top.append(&search);
        top.append(&files);
        let list = gtk::ListBox::new();
        list.set_widget_name("open-recent");
        list.set_selection_mode(gtk::SelectionMode::None);
        list.add_css_class("navigation-sidebar");
        accessible_name(&list, t!("Recent Documents"));
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_propagate_natural_height(true);
        scroll.set_max_content_height(340);
        scroll.set_child(Some(&list));
        let empty = widgets::empty_state();
        empty.set_margin_top(24);
        empty.set_margin_bottom(24);
        let pages = gtk::Stack::new();
        pages.set_vhomogeneous(false);
        pages.add_named(&scroll, Some("list"));
        pages.add_named(&empty, Some("empty"));
        let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
        content.set_size_request(320, -1);
        content.append(&top);
        content.append(&pages);
        content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        for (label, action, name) in [
            (t!("Reopen Closed Tab"), "win.reopen-tab", "open-reopen"),
            (
                t!("Clear Recent Documents"),
                "win.clear-recent",
                "open-clear",
            ),
        ] {
            let button = style_menu_button(label);
            button.set_widget_name(name);
            button.set_action_name(Some(action));
            content.append(&button);
        }
        let clear = find_widget(&content, "open-clear").and_downcast().unwrap();
        let popover = gtk::Popover::new();
        popover.add_css_class("plain-rows");
        popover.set_child(Some(&content));
        button.set_popover(Some(&popover));
        let menu = Self {
            button,
            search,
            list,
            pages,
            empty,
            shown: RefCell::default(),
            clear,
        };
        menu.width(900);
        menu
    }

    /// The word gives way to an icon when the header has little room.
    pub(super) fn width(&self, width: i32) {
        if width >= 640 {
            self.button.set_label(t!("Open"));
        } else {
            self.button.set_icon_name("document-open-symbolic");
        }
        accessible_name(&self.button, t!("Open"));
    }

    fn fill(&self) {
        self.list.remove_all();
        let wanted = self.search.text().to_lowercase();
        let documents = recent::files();
        let found: Vec<_> = documents
            .iter()
            .filter(|(_, path)| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                name.to_lowercase().contains(wanted.trim())
            })
            .take(LIMIT)
            .cloned()
            .collect();
        for (_, path) in &found {
            let labels = gtk::Box::new(gtk::Orientation::Vertical, 2);
            labels.set_margin_top(6);
            labels.set_margin_bottom(6);
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            for (text, class) in [
                (name.into_owned(), "body"),
                (windows::folder_label(path), "caption"),
            ] {
                let label = gtk::Label::new(Some(&text));
                label.set_xalign(0.);
                label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                label.add_css_class(class);
                if class == "caption" {
                    label.add_css_class("dim-label");
                    label.set_visible(!text.is_empty());
                }
                labels.append(&label);
            }
            self.list.append(&labels);
        }
        self.clear.set_visible(!documents.is_empty());
        if documents.is_empty() {
            widgets::set_empty(
                &self.empty,
                t!("No Recent Documents"),
                t!("The documents that you open or save will appear here"),
            );
        } else {
            widgets::set_empty(
                &self.empty,
                t!("No Results Found"),
                t!("Try a different search"),
            );
        }
        self.pages
            .set_visible_child_name(if found.is_empty() { "empty" } else { "list" });
        self.shown.replace(found);
    }

    fn open(&self, host: &Rc<Workspace>, index: usize) {
        let path = self.shown.borrow().get(index).map(|(_, path)| path.clone());
        if let Some(path) = path {
            self.button.popdown();
            open_path(host, &path);
        }
    }
}

pub(super) fn install(ui: &Rc<Ui>) {
    let menu = &ui.open_menu;
    let weak = Rc::downgrade(ui);
    let refresh = move || {
        if let Some(ui) = weak.upgrade() {
            ui.open_menu.fill();
        }
    };
    let Some(popover) = menu.button.popover() else {
        return;
    };
    let search = menu.search.downgrade();
    let shown = refresh.clone();
    popover.connect_show(move |_| {
        if let Some(search) = search.upgrade() {
            search.set_text("");
            search.grab_focus();
        }
        shown();
    });
    menu.search.connect_search_changed(move |_| refresh());
    let weak = Rc::downgrade(ui);
    let open = move |index: usize| {
        let ui = weak.upgrade().filter(|ui| !ui.closed.get());
        if let Some((host, ui)) = ui.and_then(|ui| Some((ui.host.upgrade()?, ui))) {
            ui.open_menu.open(&host, index);
        }
    };
    let first = open.clone();
    menu.search.connect_activate(move |_| first(0));
    menu.list
        .connect_row_activated(move |_, row| open(row.index() as usize));
    // Search entries keep Escape for themselves; here it closes the popover.
    let button = menu.button.downgrade();
    menu.search.connect_stop_search(move |_| {
        if let Some(button) = button.upgrade() {
            button.popdown();
        }
    });
    for name in ["open-files", "open-reopen", "open-clear"] {
        if let Some(entry) = find_widget(&popover, name).and_downcast::<gtk::Button>() {
            let button = menu.button.downgrade();
            entry.connect_clicked(move |_| {
                if let Some(button) = button.upgrade() {
                    button.popdown();
                }
            });
        }
    }
}
