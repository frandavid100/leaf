use super::*;

// Explicit window owners; signal handlers only borrow their Workspace weakly.
thread_local! {pub(super) static WORKSPACES:RefCell<Vec<Rc<Workspace>>>=const{RefCell::new(Vec::new())};}
pub(super) fn shutdown_workspaces() {
    let owners = WORKSPACES.with(|v| std::mem::take(&mut *v.borrow_mut()));
    for host in owners {
        for (_, ui) in host.docs.borrow().iter() {
            release_document(ui);
        }
        host.allow_close.set(true);
        host.window.destroy();
    }
}
pub(super) fn forget_workspace(host: &Rc<Workspace>) {
    WORKSPACES.with(|v| v.borrow_mut().retain(|h| !Rc::ptr_eq(h, host)));
}
pub(super) fn release_document(ui: &Rc<Ui>) {
    if ui.closed.replace(true) {
        return;
    }
    reopen::closing(ui);
    if let Some(text) = ui.text_controls.borrow().as_ref() {
        text.stop();
    }
    if let Some(ruler) = ui.ruler.borrow_mut().take() {
        ruler.stop();
    }
    stop_document_drag(ui);
    templates::dismiss(ui);
    image_drop::cancel(ui);
    ui.input_context.focus_out();
    ui.input_context.set_client_widget(None::<&gtk::Widget>);
    ui.selection_rasters.borrow_mut().clear();
    ui.toc_cache.borrow_mut().clear();
    cancel_clipboard_read(ui);
    *ui.table_pointer.borrow_mut() = TablePointer::default();
    ui.picture_drag.borrow_mut().take();
    ui.document_box.reset();
    stop_dictionary_tools(ui);
    let font_dialog = ui.font_install_dialog.borrow_mut().take();
    if let Some(dialog) = font_dialog {
        dialog.close();
    }
    let link = ui.link_dialog.borrow_mut().take();
    if let Some(window) = link {
        window.close();
    }
    let dialog = ui.annotation_dialog.borrow_mut().take();
    if let Some(dialog) = dialog {
        dialog.close();
    }
    ui.annotations.borrow_mut().take();
    if let Some(source) = ui.derived_source.borrow_mut().take() {
        source.remove();
    }
    if let Some(source) = ui.autosave_source.borrow_mut().take() {
        source.remove();
    }
    ui.printing.cancel();
    ui.disk.stop();
    let spelling = ui.spelling.borrow_mut().take();
    if let Some(s) = spelling {
        s.stop();
    }
    if let Some(id) = ui.theme_signal.borrow_mut().take() {
        adw::StyleManager::default().disconnect(id);
    }
    // The bar lives inside a tab: detach its strong TabView reference before
    // closing a whole window, where individual pages are not detached first.
    // Unmap first: libadwaita 1.5 finishes tab animations on unmap.
    // Their callbacks must run before set_view(None) frees their tab records.
    ui.tab_bar.set_visible(false);
    ui.tab_bar.set_view(None::<&adw::TabView>);
    if let Some(controller) = ui.outside_controller.borrow_mut().take() {
        if let Some(widget) = controller.widget() {
            widget.remove_controller(&controller);
        }
    }
    let current = ui.current.borrow_mut().take();
    if let Some(mut doc) = current {
        doc.session.finish_recovery();
    }
    // A popup closed before mapping may never emit closed. Restore borrowed
    // format bodies explicitly on tab teardown, then detach transient surfaces.
    let contexts = std::mem::take(&mut *ui.context_popovers.borrow_mut());
    for (weak, lease) in contexts {
        if let Some(lease) = lease {
            lease.restore();
        }
        if let Some(pop) = weak.upgrade() {
            pop.popdown();
            if pop.parent().is_some() {
                pop.unparent();
            }
        }
    }
    if let Some(elements) = ui.elements.borrow_mut().take() {
        elements.restore();
        elements.pop.popdown();
    }
    ui.review.borrow_mut().take();
    for menu in ui.format_buttons.borrow().iter() {
        if let Some(pop) = menu.popover() {
            pop.popdown();
        }
        menu.set_popover(None::<&gtk::Popover>);
    }
    if let Some(pop) = ui.table_popover.borrow_mut().take() {
        pop.popdown();
        if pop.parent().is_some() {
            pop.unparent();
        }
    }
    if let Some(panel) = ui.picture.borrow_mut().take() {
        panel.pop.popdown();
        if panel.pop.parent().is_some() {
            panel.pop.unparent();
        }
    }
    ui.style.borrow_mut().take();
    ui.paragraph.borrow_mut().take();
    ui.text_tools.borrow_mut().take();
    clear_canvas(&ui.document_box);
    clear_box(&ui.thumbnails_box);
    ui.tab_page.borrow_mut().take();
}

pub(super) fn cancel_tab_close(ui: &Rc<Ui>) {
    if let Some((view, page)) = ui.pending_tab_close.borrow_mut().take() {
        view.close_page_finish(&page, false);
    }
}

// GNOME host lifecycle. WordCraft remains an unmodified, pinned dependency.
pub(super) struct Workspace {
    pub(super) window: ApplicationWindow,
    pub(super) tabs: adw::TabView,
    pub(super) overview: adw::TabOverview,
    pub(super) docs: RefCell<Vec<(adw::TabPage, Rc<Ui>)>>,
    pub(super) allow_close: Cell<bool>,
    pub(super) close_pending: Cell<bool>,
    pub(super) shown_title: RefCell<String>,
}

pub(super) fn close_workspace(host: &Rc<Workspace>) {
    close_group::request(host);
}

/// A window without tabs, for a tab that comes from another one.
pub(super) fn empty_window(app: &Application, narrow: bool) -> Rc<Workspace> {
    let window = ApplicationWindow::builder()
        .application(app)
        .title("Leaf")
        .default_width(if narrow { 640 } else { 1140 })
        .default_height(if narrow { 600 } else { 840 })
        .build();
    if app_id() == DEVEL_ID {
        // GNOME's striped header bar for test versions.
        window.add_css_class("devel");
    }
    // Diagnostics expect the standard size.
    let remember_size = !diagnostics::any_flag(|flag| flag.starts_with("--"));
    if remember_size && let Some(size) = wordcraft_gnome::preferences::window_size() {
        window.set_default_size(size.width, size.height);
        window.set_maximized(size.maximized);
    }
    #[cfg(windows)]
    windows::keep_maximized(&window);
    let tabs = adw::TabView::new();
    // Preserve the editor's Ctrl+Home/End and Ctrl+PageUp/Down behavior.
    tabs.remove_shortcuts(adw::TabViewShortcuts::CONTROL_HOME | adw::TabViewShortcuts::CONTROL_END);
    keys::free_digits(&tabs);
    let overview = adw::TabOverview::new();
    overview.set_view(Some(&tabs));
    overview.set_child(Some(&tabs));
    overview.set_enable_new_tab(false);
    window.set_content(Some(&overview));
    let host = Rc::new(Workspace {
        window: window.clone(),
        tabs,
        overview,
        docs: RefCell::new(Vec::new()),
        allow_close: Cell::new(false),
        close_pending: Cell::new(false),
        shown_title: RefCell::new("Leaf".into()),
    });
    WORKSPACES.with(|v| v.borrow_mut().push(host.clone()));
    lifecycle_track(&host);
    disk_watch::install(&host);
    {
        let weak = Rc::downgrade(&host);
        window.connect_destroy(move |_| {
            if let Some(host) = weak.upgrade() {
                for (_, ui) in host.docs.borrow().iter() {
                    release_document(ui);
                }
                forget_workspace(&host);
            }
        });
    }
    setup_main_actions(&host, app);
    windows::install(&host, app);
    {
        let host2 = host.clone();
        host.tabs.connect_close_page(glib::clone!(
            #[weak]
            host2,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |view, page| {
                let ui = host2
                    .docs
                    .borrow()
                    .iter()
                    .find(|(p, _)| p == page)
                    .map(|(_, ui)| ui.clone());
                if let Some(ui) = ui {
                    let view = view.clone();
                    let page = page.clone();
                    let next = ui.clone();
                    ui.pending_tab_close
                        .replace(Some((view.clone(), page.clone())));
                    ask_discard(&ui, &host2.window, move || {
                        // It may have gone to another window in the meantime.
                        if !steady_tabs::is_here(&view, &page) {
                            next.pending_tab_close.borrow_mut().take();
                            return;
                        }
                        steady_tabs::prepare_close(&view, &page);
                        release_document(&next);
                        next.pending_tab_close.borrow_mut().take();
                        view.close_page_finish(&page, true);
                    });
                    glib::Propagation::Stop
                } else {
                    steady_tabs::prepare_close(view, page);
                    glib::Propagation::Proceed
                }
            }
        ));
    }
    {
        let host2 = host.clone();
        host.tabs.connect_page_detached(glib::clone!(
            #[weak]
            host2,
            move |view, page, _| {
                windows::detached(&host2, page);
                close_without_tabs(&host2, view);
            }
        ));
        // A dragged tab may still come back: wait until it is dropped somewhere.
        host.tabs.connect_is_transferring_page_notify(glib::clone!(
            #[weak]
            host2,
            move |view| close_without_tabs(&host2, view)
        ));
    }
    {
        let host2 = host.clone();
        window.connect_close_request(glib::clone!(
            #[weak]
            host2,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_| {
                if host2.allow_close.get() {
                    if remember_size {
                        // GTK keeps the restored size here while the window is maximized.
                        let (width, height) = host2.window.default_size();
                        let _ = wordcraft_gnome::preferences::set_window_size(
                            wordcraft_gnome::preferences::WindowSize {
                                width,
                                height,
                                maximized: host2.window.is_maximized(),
                            },
                        );
                    }
                    forget_workspace(&host2);
                    glib::Propagation::Proceed
                } else {
                    close_workspace(&host2);
                    glib::Propagation::Stop
                }
            }
        ));
    }
    host
}

fn close_without_tabs(host: &Rc<Workspace>, view: &adw::TabView) {
    if view.n_pages() == 0 && !view.is_transferring_page() && !host.allow_close.replace(true) {
        host.window.close();
    }
}

pub(super) fn make_window(
    app: &Application,
    sample: bool,
    sidebar: bool,
    narrow: bool,
    dark: bool,
    select_demo: bool,
    edit_demo: bool,
    format_demo: bool,
    initial: Option<(Session, String)>,
) -> ApplicationWindow {
    let host = empty_window(app, narrow);
    build_tab(
        app,
        &host,
        sample,
        sidebar,
        narrow,
        dark,
        select_demo,
        edit_demo,
        format_demo,
        initial,
    );
    if diagnostics::flag("--tabs-test") {
        blank_tab(app, &host);
        let host2 = host.clone();
        let app = app.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(1000), move || {
            if host2.tabs.n_pages() != 2 {
                std::process::exit(1);
            }
            let page = host2.tabs.nth_page(1);
            host2.tabs.close_page(&page);
            if host2.tabs.n_pages() != 1 {
                std::process::exit(1);
            }
            eprintln!("TABS_OK");
            app.quit();
        });
    }
    lifecycle_start(&host, app);
    host.window.clone()
}

pub(super) fn blank_tab(app: &Application, host: &Rc<Workspace>) {
    build_tab(
        app,
        host,
        false,
        true,
        false,
        false,
        false,
        false,
        false,
        Some((
            wordcraft_gnome::proofing_defaults::new_document(),
            wordcraft_gnome::t!("New Document").into(),
        )),
    );
    if let Some(ui) = selected_ui(host) {
        templates::offer(&ui);
    }
}

pub(super) fn show_preferences(parent: &ApplicationWindow) -> adw::PreferencesDialog {
    let dialog = adw::PreferencesDialog::new();
    dialog.set_title(wordcraft_gnome::t!("Preferences"));
    let page = adw::PreferencesPage::new();
    page.set_name(Some("general"));
    page.set_title(wordcraft_gnome::t!("General"));
    page.set_icon_name(Some("preferences-system-symbolic"));
    let identity = adw::PreferencesGroup::new();
    let name = adw::EntryRow::new();
    name.set_title(wordcraft_gnome::t!("Author Name"));
    name.set_widget_name("preferences-user-name");
    name.set_text(&wordcraft_gnome::preferences::user_name());
    identity.add(&name);
    page.add(&identity);
    let weak = dialog.downgrade();
    name.connect_changed(move |entry| {
        if entry.text().trim().is_empty() {
            entry.add_css_class("error");
            return;
        }
        entry.remove_css_class("error");
        if let Err(e) = wordcraft_gnome::preferences::set_user_name(&entry.text()) {
            if let Some(d) = weak.upgrade() {
                d.add_toast(toast(&e));
            }
            return;
        }
        WORKSPACES.with(|hosts| {
            for host in hosts.borrow().iter() {
                for (_, ui) in host.docs.borrow().iter() {
                    if let Some(d) = ui.current.borrow_mut().as_mut() {
                        let _ = d.session.run(
                            "file.setAuthor",
                            &serde_json::json!({"name":entry.text().trim()}),
                        );
                    }
                }
            }
        });
    });
    let group = adw::PreferencesGroup::new();
    let row = adw::SwitchRow::new();
    row.set_title(wordcraft_gnome::t!("Save Automatically"));
    row.set_widget_name("preferences-autosave");
    row.set_subtitle(wordcraft_gnome::t!(
        "Leaf always keeps a copy to recover your work after a problem"
    ));
    row.set_active(wordcraft_gnome::preferences::autosave_mode() == 2);
    let weak = dialog.downgrade();
    row.connect_active_notify(move |row| {
        let mode = if row.is_active() { 2 } else { 1 };
        if let Err(e) = wordcraft_gnome::preferences::set_autosave_mode(mode)
            && let Some(dialog) = weak.upgrade()
        {
            dialog.add_toast(toast(&wordcraft_gnome::i18n::interpolate(
                wordcraft_gnome::t!("Could Not Save Preferences: {e}"),
                &[("e", e)],
            )));
        }
    });
    group.add(&row);
    group.add(&word_lists::group_row(
        &dialog,
        wordcraft_gnome::t!("New Documents"),
        wordcraft_gnome::t!("Language, font and templates"),
        "preferences-new-documents",
        |dialog| {
            vec![
                new_document_language(),
                new_document_font(dialog),
                templates::preferences(dialog),
            ]
        },
    ));
    page.add(&group);
    let proofing = adw::PreferencesGroup::new();
    proofing.set_title(wordcraft_gnome::t!("Spelling and Grammar"));
    let live = option_switch(&proofing, wordcraft_gnome::t!("Review New Documents"));
    live.set_widget_name("preferences-live-proofing");
    accessible_name(&live, wordcraft_gnome::t!("Review New Documents"));
    live.set_active(wordcraft_gnome::preferences::check_spelling());
    let weak = dialog.downgrade();
    live.connect_active_notify(move |toggle| {
        if let Err(e) = set_live_proofing(toggle.is_active()) {
            if let Some(dialog) = weak.upgrade() {
                dialog.add_toast(toast(&e));
            }
        }
    });
    proofing.add(&word_lists::group_row(
        &dialog,
        wordcraft_gnome::t!("Corrections While Typing"),
        wordcraft_gnome::t!("Quotes, capitals, lists and replacements"),
        "preferences-corrections",
        |dialog| vec![corrections(dialog)],
    ));
    proofing.add(&word_lists::dictionary_row(&dialog));
    page.add(&proofing);
    dialog.add(&page);
    toolbar_preferences::add(&dialog);
    // The dialog itself has no children until it is shown.
    if let Some(content) = dialog.child() {
        icons::keep(&content, parent.scale_factor());
    }
    dialog.present(Some(parent));
    dialog
}

fn new_document_language() -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    let language = Rc::new(dialogs::LanguageRow::new(
        "preferences-document-language",
        &wordcraft_gnome::proofing_defaults::preferred_language(),
    ));
    let choice = Rc::downgrade(&language);
    language.row.connect_selected_notify(move |row| {
        let saved = choice.upgrade().and_then(|language| {
            wordcraft_gnome::preferences::set_default_language(language.tag()?).err()
        });
        if saved.is_some() {
            row.add_css_class("error");
        } else {
            row.remove_css_class("error");
        }
    });
    let row = language.row.clone();
    // The row owns the tags behind its names.
    row.connect_destroy(move |_| {
        let _ = &language;
    });
    group.add(&row);
    group
}

/// The font of new documents. Templates and existing files keep their own.
fn new_document_font(dialog: &adw::PreferencesDialog) -> adw::PreferencesGroup {
    use wordcraft_gnome::preferences;
    let group = adw::PreferencesGroup::new();
    let row = adw::ActionRow::new();
    row.set_title(wordcraft_gnome::t!("Font"));
    let describe = || {
        let defaults = wordcraft_gnome::proofing_defaults::new_document();
        let defaults = &defaults.doc.styles.default_chr;
        let mut font = gtk::pango::FontDescription::new();
        font.set_family(defaults.font.as_deref().unwrap_or_default());
        font.set_size((defaults.size.unwrap_or(12.0) * gtk::pango::SCALE as f32) as i32);
        font
    };
    let button = gtk::FontDialogButton::new(Some(gtk::FontDialog::new()));
    button.set_widget_name("preferences-document-font");
    button.set_valign(gtk::Align::Center);
    button.set_level(gtk::FontLevel::Family);
    button.set_use_size(false);
    button.set_font_desc(&describe());
    accessible_name(&button, wordcraft_gnome::t!("Font"));
    let size = adw::SpinRow::with_range(6.0, 96.0, 1.0);
    size.set_widget_name("preferences-document-font-size");
    size.set_title(wordcraft_gnome::t!("Font Size"));
    size.set_digits(1);
    size.set_value(f64::from(describe().size()) / f64::from(gtk::pango::SCALE));
    let reset = gtk::Button::from_icon_name("edit-undo-symbolic");
    reset.set_widget_name("preferences-document-font-reset");
    reset.set_valign(gtk::Align::Center);
    reset.add_css_class("flat");
    accessible_name(&reset, wordcraft_gnome::t!("Use the Original Font"));
    reset.set_sensitive(preferences::document_font().is_some());
    row.add_suffix(&reset);
    row.add_suffix(&button);
    group.add(&row);
    group.add(&size);
    // Restoring the original values is not a choice to remember.
    let restoring = Rc::new(Cell::new(false));
    let save = {
        let (button, size, reset) = (button.downgrade(), size.downgrade(), reset.downgrade());
        let (restoring, dialog) = (restoring.clone(), dialog.downgrade());
        move || {
            let (Some(button), Some(size)) = (button.upgrade(), size.upgrade()) else {
                return;
            };
            if restoring.get() {
                return;
            }
            let font = button.font_desc();
            let Some(family) = font.as_ref().and_then(|font| font.family()) else {
                return;
            };
            match preferences::set_document_font(Some((family.as_str(), size.value() as f32))) {
                Ok(()) => {
                    if let Some(reset) = reset.upgrade() {
                        reset.set_sensitive(true);
                    }
                }
                Err(error) => {
                    if let Some(dialog) = dialog.upgrade() {
                        dialog.add_toast(toast(&error));
                    }
                }
            }
        }
    };
    let save_font = save.clone();
    button.connect_font_desc_notify(move |_| save_font());
    size.connect_value_notify(move |_| save());
    let (button, size) = (button.downgrade(), size.downgrade());
    reset.connect_clicked(move |reset| {
        let (Some(button), Some(size)) = (button.upgrade(), size.upgrade()) else {
            return;
        };
        if preferences::set_document_font(None).is_ok() {
            restoring.set(true);
            button.set_font_desc(&describe());
            size.set_value(f64::from(describe().size()) / f64::from(gtk::pango::SCALE));
            restoring.set(false);
            reset.set_sensitive(false);
        }
    });
    group
}

/// What Leaf corrects while typing. A change reaches every open document at once.
fn corrections(dialog: &adw::PreferencesDialog) -> adw::PreferencesGroup {
    use wordcraft_gnome::autocorrect::{self, Correction};
    let group = adw::PreferencesGroup::new();
    for correction in Correction::ALL {
        let title = match correction {
            Correction::Quotes => wordcraft_gnome::t!("Curly Quotes"),
            Correction::SpanishQuotes => wordcraft_gnome::t!("Quotes «» in Spanish Text"),
            Correction::Capitals => wordcraft_gnome::t!("Automatic Capitals"),
            Correction::Lists => wordcraft_gnome::t!("Lists from Hyphens and Numbers"),
            Correction::Replacements => wordcraft_gnome::t!("Typos, Dashes and Symbols"),
            Correction::Links => wordcraft_gnome::t!("Links from Web Addresses"),
        };
        let switch = option_switch(&group, title);
        switch.set_widget_name(&format!("preferences-correct-{}", correction.key()));
        switch.set_active(autocorrect::enabled(correction));
        let weak = dialog.downgrade();
        switch.connect_active_notify(move |switch| {
            let on = switch.is_active();
            if let Err(e) = autocorrect::set_enabled(correction, on) {
                if let Some(dialog) = weak.upgrade() {
                    dialog.add_toast(toast(&e));
                }
                return;
            }
            WORKSPACES.with(|hosts| {
                for host in hosts.borrow().iter() {
                    for (_, ui) in host.docs.borrow().iter() {
                        if let Some(d) = ui.current.borrow_mut().as_mut() {
                            autocorrect::apply(&mut d.session, correction, on);
                        }
                    }
                }
            });
        });
    }
    group.add(&word_lists::replacements_row(dialog));
    group
}

/// WordCraft keeps a recovery copy of every document it considers modified. Show that state in
/// the tab before a copy is written or the document closes: otherwise closing does not ask, the
/// copy stays behind and the next start offers it as lost work.
pub(super) fn show_unsaved_changes(ui: &Rc<Ui>) {
    let unsaved = ui
        .current
        .borrow()
        .as_ref()
        .is_some_and(|d| d.session.dirty);
    if unsaved && !ui.dirty.replace(true) {
        sync_tab(ui);
    }
}

pub(super) fn install_autosave(ui: &Rc<Ui>) {
    let weak = Rc::downgrade(ui);
    let ticks = Rc::new(Cell::new(0u32));
    // Whether a recovery copy was being written.
    let copying = Cell::new(false);
    // The ODT check walks the whole document, so it is only computed when the
    // document-file mode needs it, and reused while the document is unchanged.
    let preservation = RefCell::new(None);
    let left_out = simple_format::Check::default();
    // Why the last automatic save failed. It is tried again when its turn comes; meanwhile the
    // changes go to a recovery copy.
    let failed: RefCell<Option<(u64, PathBuf, String)>> = RefCell::new(None);
    let source = glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
        let Some(ui) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if ui.closed.get() {
            return glib::ControlFlow::Break;
        }
        show_unsaved_changes(&ui);
        let mode = match wordcraft_gnome::preferences::autosave_mode() {
            // Earlier versions could turn recovery copies off. Only diagnostics still do.
            0 if !diagnostics::any_flag(|flag| flag.starts_with("--")) => 1,
            mode => mode,
        };
        let due = mode == 2 && ui.dirty.get() && (ticks.get() + 1) % 30 == 0;
        // The notice of a file that another program changed says that this is paused.
        let paused = if due || !disk_watch::is_current(&ui) {
            disk_watch::check(&ui)
        } else {
            ui.notices.shows(notices::Kind::Changed)
        };
        let mut reloaded = false;
        let mut copied = false;
        let mut saved = false;
        let mut saved_derived = false;
        let mut saved_in = None;
        let mut error = None;
        {
            let mut state = ui.current.borrow_mut();
            if let Some(doc) = state.as_mut() {
                let path = ui
                    .save_path
                    .borrow()
                    .clone()
                    .or_else(|| doc.session.path.clone());
                let blocked = match path.as_ref() {
                    Some(p) if mode == 2 => {
                        let key = (doc.session.document_id(), doc.session.rev(), p.clone());
                        let mut cached = preservation.borrow_mut();
                        match cached.as_ref() {
                            Some((k, result)) if *k == key => *result,
                            _ => {
                                let result = wordcraft_gnome::saving::format_preservation_error(
                                    &doc.session,
                                    p,
                                );
                                *cached = Some((key, result));
                                result
                            }
                        }
                        .or_else(|| left_out.blocked(&ui, &doc.session, p, ticks.get() + 1))
                    }
                    _ => None,
                };
                let document = doc.session.document_id();
                let still = mode == 2
                    && !paused
                    && ui.dirty.get()
                    && failed.borrow().as_ref().is_some_and(|(id, file, _)| {
                        *id == document && Some(file) == path.as_ref()
                    });
                if !still {
                    failed.take();
                }
                if mode == 1
                    || still
                    || paused
                    || (mode == 2 && path.is_none())
                    || (mode == 2 && blocked.is_some())
                    || ui.restoring.get()
                    || !doc.session.recovery_ready()
                {
                    // Never tick a dirty document in disabled mode: recovery_tick schedules writes.
                    if mode != 0 || ui.restoring.get() || !ui.dirty.get() {
                        let id = doc.session.document_id();
                        doc.session.recovery_tick();
                        reloaded = id != doc.session.document_id();
                        if reloaded {
                            ui.restoring.set(false);
                        }
                    }
                }
                ticks.set(ticks.get() + 1);
                let writing = doc.session.recovery_busy();
                copied = copying.replace(writing) && !writing;
                if mode == 2 && ui.dirty.get() && blocked.is_some() {
                    error = blocked.map(str::to_string);
                }
                if due && blocked.is_none() && !paused {
                    if let Some(path) = path {
                        let revision = doc.session.rev();
                        match wordcraft_gnome::saving::save_unattended(&mut doc.session, &path) {
                            Ok(()) => {
                                recent_previews::keep(&mut doc.session, &path);
                                failed.take();
                                ui.save_path.replace(Some(path.clone()));
                                saved_in = Some(path);
                                doc.session.finish_recovery();
                                saved = true;
                                saved_derived = doc.session.rev() != revision;
                            }
                            Err(e) => {
                                failed.replace(Some((doc.session.document_id(), path, e)));
                            }
                        }
                    }
                }
                if let Some((_, _, e)) = failed.borrow().as_ref() {
                    error = Some(e.clone());
                }
                if let Some(e) = doc.session.recovery_error() {
                    error = Some(e.to_string());
                }
            }
        }
        if reloaded {
            after_content_change(&ui);
            ui.document_name
                .replace(wordcraft_gnome::t!("Recovered Document").into());
            sync_tab(&ui);
            ui.source_path.replace(None);
            ui.save_path.replace(None);
        }
        if copied || saved {
            // Writing the document takes as much room as the document itself.
            release_memory_later(&ui);
        }
        if let Some(path) = saved_in {
            losses::saved(&ui, &path);
        }
        if saved {
            if saved_derived {
                refresh_after_content_change(&ui);
            }
            ui.source_path.replace(None);
            ui.dirty.set(false);
            sync_tab(&ui);
        }
        if ui.autosave_error.borrow().as_deref() != error.as_deref() {
            match &error {
                Some(e) => ui.notices.show(
                    notices::Kind::NotSaved,
                    wordcraft_gnome::i18n::interpolate(
                        wordcraft_gnome::t!("Your changes are not being saved: {e}"),
                        &[("e", e.clone())],
                    ),
                    wordcraft_gnome::t!("Save a Copy…"),
                    notices::save_elsewhere,
                ),
                None => ui.notices.hide(notices::Kind::NotSaved),
            }
            ui.autosave_error.replace(error);
        }
        glib::ControlFlow::Continue
    });
    ui.autosave_source.replace(Some(source));
}

pub(super) fn sync_tab(ui: &Rc<Ui>) {
    let name = ui.document_name.borrow().clone();
    let path = document_path(ui);
    if ui.folder.borrow().0 != path {
        let label = path.as_deref().map(windows::folder_label);
        disk_watch::follow(ui, path.as_deref());
        ui.folder.replace((path, label.unwrap_or_default()));
    }
    let folder = ui.folder.borrow().1.clone();
    ui.title.set_title(&name);
    ui.title.set_subtitle(&folder);
    ui.modified.set_visible(ui.dirty.get());
    if let Some(page) = ui.tab_page.borrow().as_ref() {
        page.set_title(&name);
        page.set_tooltip(&match folder.is_empty() {
            true => glib::markup_escape_text(&name).to_string(),
            false => glib::markup_escape_text(&format!("{folder}/{name}")).to_string(),
        });
        // Every key passes here: a new icon each time would draw the tabs again.
        if page.indicator_icon().is_some() != ui.dirty.get() {
            let unsaved = gio::ThemedIcon::new("unsaved-symbolic");
            page.set_indicator_icon(ui.dirty.get().then_some(&unsaved));
            page.set_indicator_tooltip(wordcraft_gnome::t!("Unsaved Changes"));
        }
    }
    if let Some(host) = ui.host.upgrade() {
        sync_window_title(&host);
    }
}

/// Name the selected document in the window switcher and for screen readers.
pub(super) fn sync_window_title(host: &Workspace) {
    let Some(ui) = selected_ui(host) else { return };
    let mark = if ui.dirty.get() { "● " } else { "" };
    let title = format!("{mark}{} — Leaf", ui.title.title());
    // A diagnostic may have named the window for its input driver.
    let shown = host.window.title().unwrap_or_default();
    if shown == host.shown_title.borrow().as_str() {
        host.window.set_title(Some(&title));
        host.shown_title.replace(title);
    }
}
