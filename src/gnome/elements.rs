use super::*;

// Temporarily borrow the same format bodies used by context actions. The
// original popovers still own their callbacks; close restores every body.
pub(super) struct ElementsPanel {
    ui: std::rc::Weak<Ui>,
    pub(super) menu: gtk::MenuButton,
    pub(super) pop: gtk::Popover,
    pub(super) stack: gtk::Stack,
    pub(super) header: Rc<FormatHeader>,
    borrowed: RefCell<Vec<(gtk::Popover, gtk::Widget, Rc<FormatHeader>)>>,
    tool_borrowed: RefCell<Vec<(gtk::Box, gtk::Widget, gtk::Box)>>,
    toc: gtk::Box,
    /// The page of an element that is only a list of actions.
    actions: gtk::Box,
    active: RefCell<String>,
    pub(super) requested_page: RefCell<Option<String>>,
    displayed: RefCell<Option<(u64, u64, wordcraft_engine::Selection)>>,
}
impl ElementsPanel {
    pub(super) fn body_for(&self, origin: &gtk::Popover) -> Option<gtk::Widget> {
        self.borrowed
            .borrow()
            .iter()
            .find(|(p, _, _)| p == origin)
            .map(|(_, w, _)| w.clone())
    }
    fn restore_tools(&self) {
        for (slot, body, page) in self.tool_borrowed.borrow_mut().drain(..) {
            page.remove(&body);
            self.stack.remove(&page);
            slot.append(&body);
        }
    }
    pub(super) fn restore(&self) {
        self.restore_tools();
        if let Some(ui) = self.ui.upgrade() {
            if let Some(p) = ui.picture.borrow().as_ref() {
                EMBEDDED_FORMAT.with(|items| {
                    items
                        .borrow_mut()
                        .retain(|(origin, _, _)| origin.upgrade().as_ref() != Some(&p.pop))
                });
            }
        }
        for (origin, body, header) in self.borrowed.borrow_mut().drain(..) {
            self.stack.remove(&body);
            origin.set_child(Some(&body));
            if let Some(row) = header.button.parent() {
                row.set_visible(true);
                if let Some(separator) = row.next_sibling() {
                    separator.set_visible(true);
                }
            }
            header.parent_back.borrow_mut().take();
            header.home();
            EMBEDDED_FORMAT.with(|items| {
                items
                    .borrow_mut()
                    .retain(|(p, _, _)| p.upgrade().as_ref() != Some(&origin))
            });
        }
    }
    pub(super) fn home(&self) {
        self.active.replace("home".into());
        self.header.home();
        self.stack.set_visible_child_name("home");
    }
    pub(super) fn show(self: &Rc<Self>, page: &str) {
        if page == "more-shapes" && self.shows("shape") && format_dock::shown(&self.pop) {
            // A step further in the open panel, whose Back button returns from it. The pressed
            // row goes away with its page, so its own handler ends first.
            let weak = Rc::downgrade(self);
            glib::idle_add_local_once(move || {
                if let Some(panel) = weak.upgrade() {
                    panel.prepare("more-shapes");
                }
            });
            return;
        }
        if let Some(ui) = self.ui.upgrade().filter(|ui| !ui.closed.get()) {
            if let Some(tools) = ui.quick_tools.borrow().as_ref() {
                tools.open_group("elements", Some(page));
                return;
            }
        } else {
            return;
        }
        if self.pop.is_visible() && self.pop.parent().as_ref() == Some(self.menu.upcast_ref()) {
            self.prepare(page);
            return;
        }
        // The native factory prepares the requested page before mapping. Opening
        // home first and replacing it can invalidate the popup's surface layout.
        self.requested_page.replace(Some(page.into()));
        self.menu.popup();
    }
    pub(super) fn prepare(self: &Rc<Self>, page: &str) {
        let Some(ui) = self.ui.upgrade().filter(|u| !u.closed.get()) else {
            return;
        };
        if !page.starts_with("image-") {
            self.restore_tools();
        }
        if page.starts_with("image-") {
            if let Some(picture) = ui.picture.borrow().as_ref() {
                picture.refresh();
                if self.stack.child_by_name(page).is_none() {
                    if let Some(slot) =
                        find_widget(&picture.context, &format!("format-row-elements-{page}"))
                            .and_downcast::<gtk::Box>()
                    {
                        if let Some(body) = slot.first_child() {
                            slot.remove(&body);
                            let panel = gtk::Box::new(gtk::Orientation::Vertical, 6);
                            panel.append(&body);
                            self.stack.add_named(&panel, Some(page));
                            self.tool_borrowed.borrow_mut().push((slot, body, panel));
                        }
                    }
                }
                EMBEDDED_FORMAT.with(|items| {
                    let mut items = items.borrow_mut();
                    items.retain(|(p, _, _)| p.upgrade().as_ref() != Some(&picture.pop));
                    items.push((
                        picture.pop.downgrade(),
                        self.pop.downgrade(),
                        self.header.pin.downgrade(),
                    ));
                });
            }
        }
        subject_menu::reset(&ui, page);
        let origin = match page {
            "table" => ui.table_popover.borrow().clone(),
            "image" => ui.picture.borrow().as_ref().map(|p| p.pop.clone()),
            _ => None,
        };
        if let Some(origin) = origin {
            if page == "table" {
                refresh_table_controls(&ui, &origin);
            }
            if let Some(picture) = ui.picture.borrow().as_ref().filter(|_| page == "image") {
                picture.refresh();
            }
            if self.body_for(&origin).is_none() {
                if format_dock::docked(&origin) {
                    format_dock::dismiss(&origin);
                }
                let Some(body) = origin.child() else { return };
                let Some(header) = ui
                    .format_group
                    .entries
                    .borrow()
                    .iter()
                    .find(|(p, _)| p.upgrade().as_ref() == Some(&origin))
                    .map(|(_, h)| h.clone())
                else {
                    return;
                };
                origin.popdown();
                origin.set_child(None::<&gtk::Widget>);
                let weak = Rc::downgrade(self);
                header.parent_back.replace(Some(Rc::new(move || {
                    if let Some(s) = weak.upgrade() {
                        s.home();
                    }
                })));
                header.home();
                if let Some(row) = header.button.parent() {
                    row.set_visible(false);
                    if let Some(separator) = row.next_sibling() {
                        separator.set_visible(false);
                    }
                }
                self.stack.add_named(&body, Some(page));
                EMBEDDED_FORMAT.with(|items| {
                    items.borrow_mut().push((
                        origin.downgrade(),
                        self.pop.downgrade(),
                        self.header.pin.downgrade(),
                    ))
                });
                self.borrowed.borrow_mut().push((origin, body, header));
            }
        } else if page == "toc" {
            self.toc_page(&ui);
        } else if ELEMENT_PAGES.contains(&page) {
            self.actions_page(&ui, page);
        }
        self.active.replace(page.into());
        self.stack
            .set_visible_child_name(if ELEMENT_PAGES.contains(&page) {
                "actions"
            } else {
                page
            });
        self.title(page);
    }
    pub(super) fn shows(&self, page: &str) -> bool {
        *self.active.borrow() == page
    }
    /// Name the page in the header, with its way back.
    pub(super) fn title(self: &Rc<Self>, page: &str) {
        let weak = Rc::downgrade(self);
        let title = match page {
            "table" => wordcraft_gnome::t!("Table"),
            "image" => wordcraft_gnome::t!("Image"),
            "toc" => wordcraft_gnome::t!("Table of Contents"),
            "shape" => wordcraft_gnome::t!("Text Box or Shape"),
            "more-shapes" => wordcraft_gnome::t!("More Shapes"),
            "note" => wordcraft_gnome::t!("Note"),
            "headers" => wordcraft_gnome::t!("Header and Footer"),
            "breaks" => wordcraft_gnome::t!("Break"),
            "cite" => wordcraft_gnome::t!("Citation"),
            "bookmark" => wordcraft_gnome::t!("Bookmark"),
            "data" => wordcraft_gnome::t!("Date and Fields"),
            id if id.starts_with("image-") => wordcraft_gnome::toolbar::tools("elements")
                .into_iter()
                .find(|t| t.id == id)
                .map_or(wordcraft_gnome::t!("Image"), |t| t.label),
            _ => wordcraft_gnome::t!("Elements"),
        };
        let further = page == "more-shapes";
        self.header.page(page, title, move || {
            if let Some(s) = weak.upgrade() {
                if further {
                    s.prepare("shape");
                } else {
                    s.home();
                }
            }
        });
    }
    pub(super) fn sync(self: &Rc<Self>) {
        if format_dock::shown(&self.pop) && self.active.borrow().starts_with("image-") {
            if let Some(ui) = self.ui.upgrade() {
                if let Some(p) = ui.picture.borrow().as_ref() {
                    p.refresh();
                    for (_, body, _) in self.tool_borrowed.borrow().iter() {
                        body.set_sensitive(p.target.borrow().is_some());
                    }
                }
            }
        }
        let active = self.active.borrow().clone();
        let actions = ELEMENT_PAGES.contains(&active.as_str());
        if !format_dock::shown(&self.pop) || !(actions || active == "toc") {
            return;
        }
        let Some(ui) = self.ui.upgrade().filter(|u| !u.closed.get()) else {
            return;
        };
        let state = ui.current.borrow().as_ref().map(|d| {
            (
                d.session.document_id(),
                d.session.rev(),
                d.session.sel.clone(),
            )
        });
        if *self.displayed.borrow() == state {
            return;
        }
        if actions {
            // The pressed row keeps the focus until its action is done.
            if !format_dock::has_focus(&ui, &self.pop) {
                self.actions_page(&ui, &active);
            }
            return;
        }
        if format_dock::has_focus(&ui, &self.pop) {
            if let Some(apply) = find_widget(&self.toc, "elements-toc-apply") {
                apply.set_sensitive(false);
            }
            if let Some(hint) = find_widget(&self.toc, "elements-stale") {
                hint.set_visible(true);
            }
        } else {
            self.toc_page(&ui);
        }
    }
    fn remember_displayed(&self, ui: &Ui) {
        self.displayed
            .replace(ui.current.borrow().as_ref().map(|d| {
                (
                    d.session.document_id(),
                    d.session.rev(),
                    d.session.sel.clone(),
                )
            }));
    }
    fn actions_page(&self, ui: &Rc<Ui>, page: &str) {
        self.remember_displayed(ui);
        clear_box(&self.actions);
        if page == "bookmark" {
            let names: Vec<_> = ui.current.borrow().as_ref().map_or(Vec::new(), |doc| {
                wordcraft_gnome::annotations::bookmarks(&doc.session)
            });
            for name in &names {
                self.actions.append(&bookmark_row(ui, name));
            }
            if !names.is_empty() {
                self.actions
                    .append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            }
        }
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        action_rows(&list, &self.pop, &element_page(ui, page), "elements-action");
        self.actions.append(&list);
        if page == "cite" {
            self.actions
                .append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            self.actions.append(&super::citations::style_row(ui));
        }
    }
    fn toc_page(self: &Rc<Self>, ui: &Rc<Ui>) {
        self.remember_displayed(ui);
        clear_box(&self.toc);
        let existing = ui.current.borrow().as_ref().and_then(|d| {
            wordcraft_gnome::references::toc_field_at(&d.session, &d.session.sel.focus)
        });
        let listed = ui
            .current
            .borrow()
            .as_ref()
            .and_then(|d| wordcraft_gnome::caption_lists::at(&d.session, &d.session.sel.focus));
        let targeted = existing.is_some() || listed.is_some();
        let (contents, index) = ui.current.borrow().as_ref().map_or((false, false), |d| {
            (
                wordcraft_gnome::references::toc_field(&d.session).is_some(),
                wordcraft_gnome::references::has_index(&d.session),
            )
        });
        let insert = style_menu_button(if contents {
            wordcraft_gnome::t!("Insert Another Table of Contents…")
        } else {
            wordcraft_gnome::t!("Insert Table of Contents…")
        });
        insert.set_widget_name("elements-insert-toc");
        // Append insertion only after every editing control below.
        let weak = Rc::downgrade(ui);
        let pop = self.pop.downgrade();
        insert.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                if let Some(p) = pop.upgrade() {
                    close_format_popover(&p);
                }
                if let Some(host) = ui.host.upgrade() {
                    show_insert_contents_dialog(&ui, &host.window);
                }
            }
        });
        let properties = gtk::Box::new(gtk::Orientation::Vertical, 6);
        properties.set_sensitive(targeted);
        let options = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_max_content_height(400);
        scroll.set_propagate_natural_height(true);
        options.append(&properties);
        scroll.set_child(Some(&options));
        self.toc.append(&scroll);
        let label = gtk::Label::new(Some(if listed.is_some() {
            wordcraft_gnome::t!("Current List")
        } else {
            wordcraft_gnome::t!("Current Table of Contents")
        }));
        label.set_xalign(0.);
        label.add_css_class("heading");
        properties.append(&label);
        let controls = gtk::Box::new(gtk::Orientation::Vertical, 6);
        properties.append(&controls);
        let apply = style_menu_button(wordcraft_gnome::t!("Apply"));
        apply.set_widget_name("elements-toc-apply");
        let action = match listed {
            Some((start, options)) => super::references::list_controls(&controls, start, options),
            None => contents_controls(ui, &controls, existing),
        };
        properties.append(&apply);
        let hint = gtk::Label::new(Some(wordcraft_gnome::t!(
            "The document has changed; open this dialog again."
        )));
        hint.set_widget_name("elements-stale");
        hint.set_wrap(true);
        hint.set_max_width_chars(30);
        hint.add_css_class("dim-label");
        hint.set_visible(false);
        options.append(&hint);
        self.toc
            .append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        {
            let update = style_menu_button(wordcraft_gnome::t!("Update Indexes"));
            update.set_widget_name("elements-toc-update");
            update.set_sensitive(index);
            let (weak, pop) = (Rc::downgrade(ui), self.pop.downgrade());
            update.connect_clicked(move |_| {
                if let Some(pop) = pop.upgrade() {
                    close_format_popover(&pop);
                }
                if let Some(ui) = weak.upgrade() {
                    super::references::reference_action(&ui, wordcraft_gnome::references::update);
                }
            });
            self.toc.append(&update);
        }
        self.toc.append(&insert);
        super::references::list_buttons(ui, &self.toc, &self.pop);
        let can_caption = ui
            .current
            .borrow()
            .as_ref()
            .is_some_and(|d| wordcraft_gnome::references::caption_kind(&d.session).is_some());
        let caption = gio::Menu::new();
        let item = gio::MenuItem::new(
            Some(wordcraft_gnome::t!("Table or Image Title")),
            Some("win.insert-caption"),
        );
        if !can_caption {
            item.set_attribute_value("unavailable", Some(&true.to_variant()));
        }
        caption.append_item(&item);
        action_rows(&self.toc, &self.pop, &caption, "elements-action");
        let identity = document_identity(ui);
        let selection = ui.current.borrow().as_ref().map(|d| d.session.sel.clone());
        let weak = Rc::downgrade(ui);
        let panel = Rc::downgrade(self);
        apply.connect_clicked(move |_| {
            let Some(ui) = weak.upgrade().filter(|u| !u.closed.get()) else {
                return;
            };
            if document_identity(&ui) != identity
                || ui.current.borrow().as_ref().map(|d| d.session.sel.clone()) != selection
            {
                ui.toasts.add_toast(toast(wordcraft_gnome::t!(
                    "The document has changed; open this dialog again."
                )));
                return;
            }
            let result = ui
                .current
                .borrow_mut()
                .as_mut()
                .map(|d| action(&mut d.session));
            match result {
                Some(Ok(())) => {
                    after_content_change(&ui);
                    if let Some(panel) = panel.upgrade() {
                        close_format_popover(&panel.pop);
                        panel.toc_page(&ui);
                    }
                }
                Some(Err(e)) => ui.toasts.add_toast(toast(&e)),
                None => {}
            }
        });
    }
}
pub(super) fn install_elements(ui: &Rc<Ui>, bar: &gtk::Box) -> Rc<ElementsPanel> {
    let menu = gtk::MenuButton::new();
    menu.set_widget_name("elements-menu");
    menu.set_icon_name("list-add-symbolic");
    menu.add_css_class("flat");
    menu.set_tooltip_text(Some(wordcraft_gnome::t!("Elements")));
    accessible_name(&menu, wordcraft_gnome::t!("Elements"));
    bar.append(&menu);
    let pop = gtk::Popover::new();
    pop.add_css_class("format-popover");
    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    for f in [
        gtk::Widget::set_margin_top,
        gtk::Widget::set_margin_bottom,
        gtk::Widget::set_margin_start,
        gtk::Widget::set_margin_end,
    ] {
        f(root.upcast_ref(), 8);
    }
    root.set_width_request(290);
    let header = format_popover_header(
        &pop,
        &root,
        wordcraft_gnome::t!("Elements"),
        &ui.format_group,
    );
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
    stack.set_interpolate_size(true);
    stack.set_vhomogeneous(false);
    stack.set_hhomogeneous(false);
    // Where the panel waits while it is closed: the menu of the toolbar has the lists.
    stack.add_named(&gtk::Box::new(gtk::Orientation::Vertical, 0), Some("home"));
    let toc = gtk::Box::new(gtk::Orientation::Vertical, 6);
    stack.add_named(&toc, Some("toc"));
    let actions = gtk::Box::new(gtk::Orientation::Vertical, 6);
    stack.add_named(&actions, Some("actions"));
    root.append(&stack);
    pop.set_child(Some(&root));
    menu.set_popover(Some(&pop));
    let s = Rc::new(ElementsPanel {
        ui: Rc::downgrade(ui),
        menu,
        pop,
        stack,
        header,
        borrowed: RefCell::new(Vec::new()),
        tool_borrowed: RefCell::new(Vec::new()),
        toc,
        actions,
        active: RefCell::new("home".into()),
        requested_page: RefCell::new(None),
        displayed: RefCell::new(None),
    });
    s.home();
    let weak = Rc::downgrade(&s);
    s.pop.connect_closed(move |pop| {
        if let Some(s) = weak.upgrade().filter(|_| !format_dock::docked(pop)) {
            if !s.ui.upgrade().is_some_and(|ui| ui.format_reflowing.get()) {
                s.restore();
                s.home();
            }
        }
    });
    s
}

/// One row for each action. Rows that lead to a page of the panel end in an arrow; the others
/// close it, unless it is pinned.
fn action_rows(
    root: &gtk::Box,
    pop: &gtk::Popover,
    model: &impl IsA<gio::MenuModel>,
    prefix: &str,
) {
    let text = |n: i32, name: &str| {
        model
            .item_attribute_value(n, name, None)
            .and_then(|value| value.str().map(str::to_owned))
    };
    for n in 0..model.n_items() {
        if let Some(section) = model.item_link(n, "section") {
            if root.first_child().is_some() {
                root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            }
            if let Some(title) = text(n, "label") {
                let label = gtk::Label::new(Some(&title));
                label.set_xalign(0.);
                label.set_margin_start(7);
                label.add_css_class("dim-label");
                root.append(&label);
            }
            action_rows(root, pop, &section, prefix);
            continue;
        }
        let label = text(n, "label").unwrap_or_default();
        let action = text(n, "action").unwrap_or_default();
        let id = action
            .trim_start_matches("win.")
            .trim_start_matches("elements-")
            .trim_start_matches("insert-");
        let button = style_menu_button(&label);
        button.set_widget_name(&format!("{prefix}-{id}"));
        if model.item_attribute_value(n, "unavailable", None).is_some() {
            button.set_sensitive(false);
        } else {
            button.set_action_name(Some(&action));
        }
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let name = gtk::Label::new(Some(&label));
        name.set_xalign(0.);
        name.set_hexpand(true);
        row.append(&name);
        button.replace_label(Some(&row));
        accessible_name(&button, &label);
        if action.starts_with("win.elements-") {
            row.append(&gtk::Image::from_icon_name("go-next-symbolic"));
        } else {
            let pop = pop.downgrade();
            button.connect_clicked(move |_| {
                // The action itself runs after this handler.
                let pop = pop.clone();
                glib::idle_add_local_once(move || {
                    if let Some(pop) = pop.upgrade() {
                        close_format_popover(&pop);
                    }
                });
            });
        }
        root.append(&button);
    }
}
