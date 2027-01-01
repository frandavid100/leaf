//! Tabs that change window, the menu of a tab, the folder under the title and full screen.
use super::*;
use wordcraft_gnome::t;

thread_local! {
    // A dragged tab belongs to no window until it is dropped.
    static IN_TRANSIT: RefCell<Vec<(adw::TabPage, Rc<Ui>)>> = const { RefCell::new(Vec::new()) };
}

/// The tab left this window. One that was not closed is on its way to another place.
pub(super) fn detached(host: &Workspace, page: &adw::TabPage) {
    let mut docs = host.docs.borrow_mut();
    if let Some(index) = docs.iter().position(|(p, _)| p == page) {
        let (page, ui) = docs.remove(index);
        if !ui.closed.get() {
            IN_TRANSIT.with(|tabs| tabs.borrow_mut().push((page, ui)));
        }
    }
}

/// A tab dropped in this window. The controls of a tab hold on to the window that they were
/// built for, so the document moves to a new tab in the same place.
pub(super) fn attached(host: &Rc<Workspace>, page: &adw::TabPage) {
    let Some(ui) = IN_TRANSIT.with(|tabs| {
        let mut tabs = tabs.borrow_mut();
        let index = tabs.iter().position(|(p, _)| p == page)?;
        Some(tabs.remove(index).1)
    }) else {
        return;
    };
    if ui.host.upgrade().is_some_and(|old| Rc::ptr_eq(&old, host)) {
        host.docs.borrow_mut().push((page.clone(), ui));
        refresh_main_actions(host);
        return;
    }
    let (weak, page) = (Rc::downgrade(host), page.clone());
    glib::idle_add_local_once(move || match weak.upgrade() {
        Some(host) => adopt(&host, &page, ui),
        None => release_document(&ui),
    });
}

fn adopt(host: &Rc<Workspace>, page: &adw::TabPage, old: Rc<Ui>) {
    let (Some(app), Some(doc)) = (host_app(host), old.current.borrow_mut().take()) else {
        release_document(&old);
        return;
    };
    let position = host.tabs.page_position(page);
    let name = old.document_name.borrow().clone();
    let paths = (old.save_path.take(), old.source_path.take());
    let dirty = old.dirty.get();
    // Without its document and its paths, releasing the old tab closes nothing.
    release_document(&old);
    build_tab(
        &app,
        host,
        false,
        wordcraft_gnome::preferences::sidebar_shown(),
        false,
        false,
        false,
        false,
        false,
        Some((doc.session, name)),
    );
    let Some(ui) = selected_ui(host) else { return };
    if let Some(new) = ui.tab_page.borrow().as_ref() {
        host.tabs.reorder_page(new, position);
    }
    host.tabs.close_page(page);
    ui.save_path.replace(paths.0);
    ui.source_path.replace(paths.1);
    ui.dirty.set(dirty);
    if let Some(path) = document_path(&ui) {
        losses::check(&ui, &path);
        notices::check_writable(&ui, &path);
    }
    sync_tab(&ui);
    assistant::recall(&ui);
    reopen::reveal_place(&ui);
    host.window.present();
    ui.document_box.grab_focus();
}

fn move_to_window(host: &Rc<Workspace>, page: &adw::TabPage) {
    if let Some(app) = host_app(host).filter(|_| host.tabs.n_pages() > 1) {
        let new = empty_window(&app, false);
        host.tabs.transfer_page(page, &new.tabs, 0);
        new.window.present();
    }
}

/// When Windows itself maximizes the window (its title bar menu or the taskbar), GTK does not
/// take it as asked for, and goes back to the normal size as soon as the contents change. Asking
/// for the same state again keeps it.
#[cfg(windows)]
pub(super) fn keep_maximized(window: &ApplicationWindow) {
    window.connect_maximized_notify(|window| {
        // GTK tells it while Windows is still changing the window.
        glib::idle_add_local_once(glib::clone!(
            #[weak]
            window,
            move || {
                let Some(surface) = window.surface().and_downcast::<gdk::Toplevel>() else {
                    return;
                };
                let other = gdk::ToplevelState::MINIMIZED | gdk::ToplevelState::FULLSCREEN;
                if surface.state().intersects(other) {
                    return;
                }
                if window.is_maximized() {
                    window.maximize();
                } else {
                    window.unmaximize();
                }
            }
        ));
    });
}

pub(super) fn install(host: &Rc<Workspace>, app: &Application) {
    let weak = Rc::downgrade(host);
    host.tabs.connect_page_attached(move |_, page, _| {
        if let Some(host) = weak.upgrade() {
            attached(&host, page);
        }
    });
    let app = app.downgrade();
    host.tabs.connect_create_window(move |_| {
        let new = empty_window(&app.upgrade()?, false);
        new.window.present();
        Some(new.tabs.clone())
    });
    // The menu acts on the tab under the pointer, which may not be the selected one.
    let target: Rc<RefCell<Option<glib::WeakRef<adw::TabPage>>>> = Rc::default();
    let shown = target.clone();
    let weak = Rc::downgrade(host);
    host.tabs.connect_setup_menu(move |view, page| {
        shown.replace(page.map(ObjectExt::downgrade));
        let Some(host) = weak.upgrade() else { return };
        for name in ["tab-move", "tab-close-others"] {
            if let Some(action) = host.window.lookup_action(name).and_downcast() {
                gio::SimpleAction::set_enabled(&action, view.n_pages() > 1);
            }
        }
    });
    type Run = fn(&Rc<Workspace>, &adw::TabPage);
    let actions: [(&str, Run); 4] = [
        ("tab-move", move_to_window),
        ("tab-duplicate", |host, page| {
            let docs = host.docs.borrow();
            let ui = docs
                .iter()
                .find(|(p, _)| p == page)
                .map(|(_, ui)| ui.clone());
            drop(docs);
            if let Some(ui) = ui {
                file_actions::duplicate(host, &ui);
            }
        }),
        ("tab-close-others", |host, page| {
            host.tabs.close_other_pages(page)
        }),
        ("tab-close", |host, page| host.tabs.close_page(page)),
    ];
    for (name, run) in actions {
        let target = target.clone();
        window_action(host, name, move |host| {
            let page = target.borrow().as_ref().and_then(glib::WeakRef::upgrade);
            if let Some(page) = page.or_else(|| host.tabs.selected_page()) {
                run(host, &page);
            }
        });
    }
    let menu = gio::Menu::new();
    for entries in [
        &[
            (t!("Move to New Window"), "tab-move"),
            (t!("Duplicate"), "tab-duplicate"),
        ][..],
        &[
            (t!("Close Other Tabs"), "tab-close-others"),
            (t!("Close"), "tab-close"),
        ][..],
    ] {
        let section = gio::Menu::new();
        for (label, action) in entries {
            menu_item(&section, label, action, None);
        }
        menu.append_section(None, &section);
    }
    host.tabs.set_menu_model(Some(&menu));
}

/// The folder of a document, as it is shown under the title. The document portal gives a
/// sandboxed Leaf a path of its own and keeps the real one in an attribute of the file.
pub(super) fn folder_label(path: &Path) -> String {
    let real = if in_document_portal(path) {
        let attribute = "xattr::document-portal.host-path";
        gio::File::for_path(path)
            .query_info(
                attribute,
                gio::FileQueryInfoFlags::NONE,
                None::<&gio::Cancellable>,
            )
            .ok()
            .and_then(|info| info.attribute_as_string(attribute))
            .map(|path| PathBuf::from(path.trim_end_matches("\\x00")))
    } else {
        Some(path.to_path_buf())
    };
    let Some(folder) = real.as_deref().and_then(Path::parent) else {
        return String::new();
    };
    match folder.strip_prefix(glib::home_dir()) {
        Ok(inside) if inside.as_os_str().is_empty() => "~".into(),
        Ok(inside) => format!("~/{}", inside.display()),
        Err(_) => folder.display().to_string(),
    }
}

/// True for a menu or an entry of this bar that is in use.
fn busy(bar: &impl IsA<gtk::Widget>) -> bool {
    fn open_menu(widget: &gtk::Widget) -> bool {
        if widget
            .downcast_ref::<gtk::MenuButton>()
            .is_some_and(gtk::MenuButton::is_active)
        {
            return true;
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            if open_menu(&widget) {
                return true;
            }
            child = widget.next_sibling();
        }
        false
    }
    let bar = bar.upcast_ref::<gtk::Widget>();
    open_menu(bar)
        || bar
            .root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| focus.is_ancestor(bar))
}

/// In full screen only the pages are in sight. A bar appears when the pointer reaches its
/// edge, or with F10, and leaves with the pointer.
pub(super) fn install_fullscreen(ui: &Rc<Ui>, window: &ApplicationWindow, top: &gtk::Box) {
    let sidebar = Rc::new(Cell::new(false));
    let weak = Rc::downgrade(ui);
    let apply = move |window: &ApplicationWindow| {
        let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        let full = window.is_fullscreen();
        if full == ui.bars.is_extend_content_to_top_edge() {
            return;
        }
        ui.bars.set_extend_content_to_top_edge(full);
        ui.bars.set_extend_content_to_bottom_edge(full);
        let style = if full {
            adw::ToolbarStyle::Raised
        } else {
            adw::ToolbarStyle::Flat
        };
        ui.bars.set_top_bar_style(style);
        ui.bars.set_bottom_bar_style(style);
        ui.bars.set_reveal_top_bars(!full);
        ui.bars.set_reveal_bottom_bars(!full);
        if full {
            sidebar.set(ui.sidebar.shows_sidebar());
            ui.sidebar.set_show_sidebar(false);
        } else if sidebar.get() {
            ui.sidebar.set_show_sidebar(true);
        }
    };
    apply(window);
    window.connect_fullscreened_notify(apply);
    let motion = gtk::EventControllerMotion::new();
    motion.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (weak, top) = (Rc::downgrade(ui), top.downgrade());
    motion.connect_motion(move |_, _, y| {
        let (Some(ui), Some(top)) = (weak.upgrade(), top.upgrade()) else {
            return;
        };
        if !ui.bars.is_extend_content_to_top_edge() {
            return;
        }
        let height = f64::from(ui.bars.height());
        if y < 3.0 {
            ui.bars.set_reveal_top_bars(true);
        } else if y > f64::from(top.height()) + 24.0 && !busy(&top) {
            ui.bars.set_reveal_top_bars(false);
        }
        if y > height - 3.0 {
            ui.bars.set_reveal_bottom_bars(true);
        } else if y < height - f64::from(ui.format_toolbar.height()) - 24.0
            && !busy(&ui.format_toolbar)
        {
            ui.bars.set_reveal_bottom_bars(false);
        }
    });
    ui.bars.add_controller(motion);
}

/// Close every window. Those with unsaved changes ask first, as when closed one by one.
pub(super) fn quit() {
    let windows: Vec<_> = WORKSPACES.with(|hosts| {
        let hosts = hosts.borrow();
        hosts.iter().map(|host| host.window.clone()).collect()
    });
    for window in windows {
        window.close();
    }
}

/// On a Mac the keys stay with the window in front, be it Leaf's or another application's, and
/// not with the one that asks. Other systems move them by themselves.
pub(super) fn bring_to_ask(_window: &ApplicationWindow) {
    #[cfg(target_os = "macos")]
    {
        _window.present();
        updates::come_forward();
    }
}
