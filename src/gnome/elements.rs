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
        // GTK does not open a popover that is taller than the space it has.
        let window = self.ui.upgrade().and_then(|ui| ui.host.upgrade());
        let height = window.map_or(850, |host| host.window.height());
        if let Some(scroll) = self.stack.child_by_name("home") {
            if let Some(scroll) = scroll.downcast_ref::<gtk::ScrolledWindow>() {
                scroll.set_max_content_height((height - 130).clamp(200, 640));
            }
        }
        self.stack.set_visible_child_name("home");
    }
    pub(super) fn show(self: &Rc<Self>, page: &str) {
        if let Some(ui) = self.ui.upgrade().filter(|ui| !ui.closed.get()) {
            if let Some(tools) = ui.quick_tools.borrow().as_ref() {
                if format_dock::shown(&self.pop)
                    && self.pop.parent().as_ref() == Some(tools.overflow.upcast_ref())
                    && self.header.entry_page.borrow().is_none()
                {
                    // A row inside More Elements is nested navigation, so its
                    // Back target remains that page before the shared root.
                    self.prepare(page);
                } else {
                    tools.open_group("elements", Some(page));
                }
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
        }
        self.active.replace(page.into());
        self.stack.set_visible_child_name(page);
        let weak = Rc::downgrade(self);
        let title = match page {
            "table" => wordcraft_gnome::t!("Table"),
            "image" => wordcraft_gnome::t!("Image"),
            "toc" => wordcraft_gnome::t!("Table of Contents"),
            id if id.starts_with("image-") => wordcraft_gnome::toolbar::tools("elements")
                .into_iter()
                .find(|t| t.id == id)
                .map_or(wordcraft_gnome::t!("Image"), |t| t.label),
            _ => wordcraft_gnome::t!("Elements"),
        };
        self.header.page(page, title, move || {
            if let Some(s) = weak.upgrade() {
                s.home();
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
        if !format_dock::shown(&self.pop) || self.active.borrow().as_str() != "toc" {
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
    fn toc_page(self: &Rc<Self>, ui: &Rc<Ui>) {
        self.displayed
            .replace(ui.current.borrow().as_ref().map(|d| {
                (
                    d.session.document_id(),
                    d.session.rev(),
                    d.session.sel.clone(),
                )
            }));
        clear_box(&self.toc);
        let insert = style_menu_button(wordcraft_gnome::t!("Insert Table of Contents…"));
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
        let existing = ui.current.borrow().as_ref().and_then(|d| {
            wordcraft_engine::cmd::references::caret_in_toc(&d.session)
                .then(|| wordcraft_gnome::references::toc_field(&d.session))
                .flatten()
        });
        let targeted = existing.is_some();
        let properties = gtk::Box::new(gtk::Orientation::Vertical, 6);
        properties.set_sensitive(targeted);
        self.toc
            .set_tooltip_text((!targeted).then_some(wordcraft_gnome::t!(
                "Place the cursor in a table of contents."
            )));
        let options = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_max_content_height(400);
        scroll.set_propagate_natural_height(true);
        options.append(&properties);
        scroll.set_child(Some(&options));
        self.toc.append(&scroll);
        let label = gtk::Label::new(Some(wordcraft_gnome::t!("Current Table of Contents")));
        label.set_xalign(0.);
        label.add_css_class("heading");
        properties.append(&label);
        let controls = gtk::Box::new(gtk::Orientation::Vertical, 6);
        properties.append(&controls);
        let apply = style_menu_button(wordcraft_gnome::t!("Apply"));
        apply.set_widget_name("elements-toc-apply");
        let action = contents_controls(ui, &controls, existing);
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
        self.toc.append(&insert);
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
    let home = gtk::Box::new(gtk::Orientation::Vertical, 2);
    elements_home(&home, &elements_menu().upcast::<gio::MenuModel>());
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_propagate_natural_height(true);
    scroll.set_child(Some(&home));
    stack.add_named(&scroll, Some("home"));
    let toc = gtk::Box::new(gtk::Orientation::Vertical, 6);
    stack.add_named(&toc, Some("toc"));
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

fn elements_home(root: &gtk::Box, model: &gio::MenuModel) {
    for n in 0..model.n_items() {
        if let Some(section) = model.item_link(n, "section") {
            if root.first_child().is_some() {
                root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            }
            if let Some(title) = model
                .item_attribute_value(n, "label", None)
                .and_then(|v| v.str().map(str::to_owned))
            {
                let label = gtk::Label::new(Some(&title));
                label.set_xalign(0.);
                label.set_margin_start(7);
                label.add_css_class("dim-label");
                root.append(&label);
            }
            elements_home(root, &section);
            continue;
        }
        let label = model
            .item_attribute_value(n, "label", None)
            .and_then(|v| v.str().map(str::to_owned))
            .unwrap_or_default();
        if let Some(submenu) = model.item_link(n, "submenu") {
            let action = submenu
                .item_attribute_value(0, "action", None)
                .and_then(|v| v.str().map(str::to_owned))
                .unwrap_or_default();
            if action.contains("insert-header") || action.contains("insert-footer") {
                elements_home(root, &submenu);
                continue;
            }
            let button = gtk::MenuButton::new();
            button.set_has_frame(false);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let name = gtk::Label::new(Some(&label));
            name.set_xalign(0.);
            name.set_hexpand(true);
            // In line with the rows without a submenu.
            name.set_margin_start(7);
            row.append(&name);
            row.append(&gtk::Image::from_icon_name("go-next-symbolic"));
            button.set_child(Some(&row));
            button.set_menu_model(Some(&submenu));
            if action.contains("break") {
                button.set_widget_name("format-row-elements-breaks");
            }
            accessible_name(&button, &label);
            root.append(&button);
        } else {
            let button = style_menu_button(&label);
            if let Some(action) = model
                .item_attribute_value(n, "action", None)
                .and_then(|v| v.str().map(str::to_owned))
            {
                button.set_action_name(Some(&action));
                let id = action
                    .trim_start_matches("win.")
                    .trim_start_matches("elements-")
                    .trim_start_matches("insert-");
                button.set_widget_name(&format!("format-row-elements-{id}"));
            }
            root.append(&button);
        }
    }
}
