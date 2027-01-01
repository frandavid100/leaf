//! Native toolbar placement derived from persistent application preferences.
//! Existing panels and Session commands own every action in either location.
use super::*;
use wordcraft_gnome::toolbar::{ELEMENTS, Placement, Subject};

pub(super) struct QuickTools {
    style_name: gtk::Label,
    alignment: gtk::Button,
    ui: std::rc::Weak<Ui>,
    width: Cell<i32>,
    left_out: RefCell<Vec<Vec<String>>>,
    subject: Cell<Subject>,
    separators: Vec<gtk::Separator>,
    opening: Cell<bool>,
    groups: Vec<(&'static str, gtk::Box, Vec<(String, gtk::Widget)>)>,
    toggles: Vec<(gtk::Button, gtk::Label, &'static str)>,
    pub(super) overflow: gtk::MenuButton,
    overflow_pop: gtk::Popover,
    overflow_main: gtk::Box,
    overflow_header: Rc<FormatHeader>,
    /// The first page of the menu and, beside it, the lists of its "More Options".
    overflow_stack: gtk::Stack,
    origins: Vec<(&'static str, gtk::Popover)>,
    swatches: Vec<(&'static str, gtk::DrawingArea)>,
    /// The colors in the swatches, in their order.
    swatch_colors: RefCell<Vec<String>>,
}

/// Paragraph tools that repeat, for the toolbar, part of the pages of List and Indents.
const IN_ANOTHER_PAGE: [&str; 9] = [
    "bullets",
    "numbering",
    "multilevel",
    "list-remove",
    "list-level",
    "list-continue",
    "list-restart",
    "indent",
    "outdent",
];

/// A row of the menu at the end of the toolbar.
fn menu_row(icon: &str, label: &str, leads: bool) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("flat");
    button.add_css_class("menu-row");
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&gtk::Image::from_icon_name(icon));
    let name = gtk::Label::new(Some(label));
    name.set_xalign(0.);
    name.set_hexpand(true);
    row.append(&name);
    if leads {
        row.append(&gtk::Image::from_icon_name("go-next-symbolic"));
    } else {
        row.append(&gtk::Label::new(None));
    }
    button.set_child(Some(&row));
    accessible_name(&button, label);
    button
}

fn icon_button(icon: &str, label: &str, name: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.add_css_class("flat");
    button.set_widget_name(name);
    button.set_tooltip_text(Some(label));
    accessible_name(&button, label);
    button
}

fn shortcut(
    ui: &Rc<Ui>,
    button: gtk::Button,
    icon: &str,
    label: &str,
    key: &'static str,
    command: &'static str,
) -> (gtk::Button, gtk::Label, &'static str) {
    button.set_widget_name(&format!("format-quick-{key}"));
    button.set_tooltip_text(Some(label));
    accessible_name(&button, label);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&gtk::Image::from_icon_name(icon)));
    let mixed = gtk::Label::new(Some("−"));
    mixed.add_css_class("heading");
    mixed.set_halign(gtk::Align::End);
    mixed.set_valign(gtk::Align::End);
    mixed.set_visible(false);
    mixed.set_widget_name(&format!("format-quick-{key}-mixed"));
    overlay.add_overlay(&mixed);
    button.set_child(Some(&overlay));
    let weak = Rc::downgrade(ui);
    button.connect_clicked(move |_| {
        let Some(ui) = weak.upgrade().filter(|u| !u.closed.get()) else {
            return;
        };
        if matches!(key, "underline" | "strike" | "superscript") {
            let palette = ui
                .text_tools
                .borrow()
                .as_ref()
                .and_then(|t| t.palette.borrow().clone());
            if let Some(palette) = palette {
                let check = match key {
                    "underline" => &palette.underline_check,
                    "strike" => &palette.strike_check,
                    _ => &palette.superscript,
                };
                check.set_active(!check.is_active() || check.is_inconsistent());
            }
            ui.document_box.grab_focus();
            caret_ensure_visible(&ui);
            return;
        }
        let args = if matches!(key, "bullets" | "numbering") {
            serde_json::json!({})
        } else {
            let state = selection_character(&ui);
            let active = if key == "underline" {
                state[key].as_str().is_some_and(|v| v != "none")
            } else {
                state[key].as_bool().unwrap_or(false)
            };
            serde_json::json!({"value": !active})
        };
        if let Err(error) = format_execute(&ui, command, args) {
            ui.toasts.add_toast(toast(&error));
        }
        ui.document_box.grab_focus();
        caret_ensure_visible(&ui);
    });
    (button, mixed, key)
}

impl QuickTools {
    pub(super) fn width(&self, width: i32) {
        if self.width.replace(width) != width {
            self.layout();
        }
    }

    /// The saved tools and those of what is selected.
    fn placements(&self, group: &str) -> Vec<(String, Placement)> {
        wordcraft_gnome::toolbar::for_subject(
            group,
            wordcraft_gnome::preferences::toolbar_placements(group),
            self.subject.get(),
        )
    }

    /// Follow the selection: a picture or a table brings its own tools.
    pub(super) fn follow(&self, ui: &Rc<Ui>) {
        let subject = ui.current.borrow().as_ref().map_or(Subject::Text, |d| {
            if picture_properties_target(&d.session).is_some() {
                Subject::Picture
            } else if wordcraft_gnome::tables::in_table(&d.session) {
                Subject::Table
            } else {
                Subject::Text
            }
        });
        if self.subject.replace(subject) != subject {
            self.layout();
            self.follow_subject();
        }
    }

    /// The text tools stay where they are, but do nothing to a picture.
    fn follow_subject(&self) {
        let usable = self.subject.get() != Subject::Picture;
        for (group, container, _) in &self.groups {
            if *group == "text" {
                container.set_sensitive(usable);
            }
        }
        if let Some(section) = find_widget(&self.overflow_main, "overflow-group-text") {
            section.set_sensitive(usable);
        }
    }

    pub(super) fn layout(&self) {
        let own = wordcraft_gnome::toolbar::own_tools(self.subject.get());
        let mut measured = Vec::new();
        // The order in which the tools that can wait in the menu get their room: those of the
        // selection, then the first ones of every group, then the second ones.
        let mut turns = Vec::new();
        // Style, fixed overflow, group separators and normal native spacing.
        let mut available = self.width.get() - 270;
        for (group, _, tools) in &self.groups {
            let mut turn = 0;
            for (id, mode) in self.placements(group) {
                let widget = &tools.iter().find(|(key, _)| key == &id).unwrap().1;
                widget.set_visible(true);
                let cost = widget.measure(gtk::Orientation::Horizontal, -1).1.max(34) + 6;
                match mode {
                    Placement::Always => available -= cost,
                    Placement::IfRoom => {
                        let own = own.contains(&id.as_str());
                        turns.push(((!own, turn), measured.len()));
                        turn += i32::from(!own);
                    }
                    Placement::More => {}
                }
                measured.push((*group, id, mode, cost));
            }
        }
        let mut fits: Vec<_> = measured
            .iter()
            .map(|(_, _, mode, _)| *mode == Placement::Always)
            .collect();
        turns.sort_by_key(|(turn, _)| *turn);
        for (_, index) in turns {
            let cost = measured[index].3;
            if cost > available {
                // The ones after it wait too, so that the toolbar always fills in one order.
                break;
            }
            available -= cost;
            fits[index] = true;
        }
        for ((group, container, tools), separator) in self.groups.iter().zip(&self.separators) {
            let mut previous: Option<gtk::Widget> = None;
            // A group with nothing to show takes its line with it.
            separator.set_visible(
                measured
                    .iter()
                    .zip(&fits)
                    .any(|((key, _, _, _), visible)| key == group && *visible),
            );
            for ((_, id, _, _), visible) in measured
                .iter()
                .zip(&fits)
                .filter(|((key, _, _, _), _)| key == group)
            {
                let widget = &tools.iter().find(|(key, _)| key == id).unwrap().1;
                container.reorder_child_after(widget, previous.as_ref());
                previous = Some(widget.clone());
                widget.set_visible(*visible);
            }
        }
        self.filter_menus();
        self.rebuild_overflow();
    }

    /// The tools of a group that wait in the menu because they do not fit.
    fn left_out(&self, group: &str, tools: &[(String, gtk::Widget)]) -> Vec<String> {
        let mut placements = self.placements(group);
        placements.retain(|(id, mode)| {
            let widget = &tools.iter().find(|(key, _)| key == id).unwrap().1;
            *mode == Placement::IfRoom && !widget.get_visible()
        });
        placements.into_iter().map(|(id, _)| id).collect()
    }

    /// The tools of a group that are only in "More Options". Those that belong to another tool
    /// of the group are in its page.
    fn only_more(&self, group: &str) -> Vec<String> {
        let mut placements = self.placements(group);
        placements.retain(|(id, mode)| {
            let listed = match group {
                "elements" => ELEMENTS.contains(&id.as_str()),
                "paragraph" => !IN_ANOTHER_PAGE.contains(&id.as_str()),
                _ => true,
            };
            *mode == Placement::More && listed
        });
        placements.into_iter().map(|(id, _)| id).collect()
    }

    /// Show one page of the menu: the first one, or a list of "More Options".
    fn list(&self, page: &str) {
        self.overflow_stack.set_visible_child_name(page);
        let (title, parent) = match page {
            "text" => (wordcraft_gnome::t!("More Text Options"), "main"),
            "paragraph" => (wordcraft_gnome::t!("More Paragraph Options"), "main"),
            "elements" => (wordcraft_gnome::t!("More Element Options"), "main"),
            "effects" => (wordcraft_gnome::t!("Effects"), "text"),
            "pagination" => (
                wordcraft_gnome::t!("Breaks and Lines Together"),
                "paragraph",
            ),
            _ => {
                self.overflow_header.home();
                self.overflow_header.hide_floating();
                return;
            }
        };
        self.overflow_header.show_floating();
        let weak = self.ui.clone();
        self.overflow_header.back(title, move || {
            if let Some(ui) = weak.upgrade()
                && let Some(tools) = ui.quick_tools.borrow().as_ref()
            {
                tools.list(parent);
            }
        });
    }

    /// A row that leads to a list.
    fn list_row(&self, icon: &str, label: &str, page: &'static str) -> gtk::Button {
        let row = menu_row(icon, label, true);
        row.set_widget_name(&format!("overflow-more-{page}"));
        let weak = self.ui.clone();
        row.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade()
                && let Some(tools) = ui.quick_tools.borrow().as_ref()
            {
                tools.list(page);
            }
        });
        row
    }

    fn fill_list(&self, page: &str, rows: impl Iterator<Item = gtk::Button>) {
        let list = self
            .overflow_stack
            .child_by_name(page)
            .and_downcast::<gtk::Box>()
            .unwrap_or_else(|| {
                let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
                self.overflow_stack.add_named(&list, Some(page));
                list
            });
        clear_box(&list);
        for row in rows {
            list.append(&row);
        }
    }

    /// The list of a group. Tools of the same kind share one row.
    fn more_list(&self, group: &'static str, ids: &[String]) {
        let (kind, page, icon, label): (&[&str], _, _, _) = match group {
            "text" => (
                &["outline", "shadow", "emboss", "engrave"],
                "effects",
                "font-outline-symbolic",
                wordcraft_gnome::t!("Effects"),
            ),
            "paragraph" => (
                &["keepNext", "keepLines", "pageBreakBefore", "widowControl"],
                "pagination",
                "view-continuous-symbolic",
                wordcraft_gnome::t!("Breaks and Lines Together"),
            ),
            _ => (&[], "", "", ""),
        };
        let (same, _): (Vec<_>, Vec<_>) = ids.iter().partition(|id| kind.contains(&id.as_str()));
        let joined = same.len() > 1;
        let tool = |id: &String| self.tool_row(group, id, "more-tool");
        let mut rows = Vec::new();
        for id in ids {
            if joined && same.contains(&id) {
                if same.first() == Some(&id) {
                    rows.push(self.list_row(icon, label, page));
                }
            } else {
                rows.push(tool(id));
            }
        }
        self.fill_list(group, rows.into_iter());
        if joined {
            self.fill_list(page, same.into_iter().map(tool));
        }
    }

    /// GTK does not open a popover that is taller than the space it has.
    fn fit_height(&self) {
        let host = self.ui.upgrade().and_then(|ui| ui.host.upgrade());
        let height = host.map_or(850, |host| host.window.height());
        if let Some(scroll) = self
            .overflow_main
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
        {
            scroll.set_max_content_height((height - 130).clamp(200, 640));
        }
    }

    /// A tool that is not in the toolbar: it does the same, or opens the same page.
    fn tool_row(&self, group: &'static str, id: &str, name: &str) -> gtk::Button {
        let tool = wordcraft_gnome::toolbar::tools(group)
            .into_iter()
            .find(|tool| tool.id == id)
            .unwrap();
        let (_, _, tools) = self
            .groups
            .iter()
            .find(|(key, _, _)| *key == group)
            .unwrap();
        let widget = tools.iter().find(|(key, _)| key == id).unwrap().1.clone();
        let button = menu_row(tool.icon, tool.label, !widget.is::<gtk::Button>());
        button.set_widget_name(&format!("{name}-{group}-{id}"));
        if let Some(state) = button.child().and_then(|row| row.last_child())
            && widget.is::<gtk::Button>()
        {
            state.set_widget_name(&format!("overflow-state-{group}-{id}"));
        }
        widget
            .bind_property("sensitive", &button, "sensitive")
            .sync_create()
            .build();
        let (weak, id) = (self.ui.clone(), id.to_owned());
        button.connect_clicked(move |button| {
            let Some(ui) = weak.upgrade() else { return };
            if let Some(tool) = widget.downcast_ref::<gtk::Button>() {
                tool.emit_clicked();
                if let Some(pop) = button
                    .ancestor(gtk::Popover::static_type())
                    .and_downcast::<gtk::Popover>()
                    .filter(|_| !ui.format_group.pinned.get())
                {
                    pop.popdown();
                }
                return;
            }
            if let Some(tools) = ui.quick_tools.borrow().as_ref() {
                tools.open_group(group, Some(&id));
            }
        });
        button
    }

    /// The menu has a section for each group: first the tools that did not fit, then its own
    /// "More Options". A section with nothing else is one more row, without a title.
    fn rebuild_overflow(&self) {
        let mut left_out: Vec<_> = self
            .groups
            .iter()
            .map(|(group, _, tools)| self.left_out(group, tools))
            .collect();
        let more: Vec<_> = self
            .groups
            .iter()
            .map(|(group, _, _)| self.only_more(group))
            .collect();
        left_out.extend(more.iter().cloned());
        // While the window changes its size this runs for every width. Rows that would be the
        // same stay: GTK 4.14 can fail if an icon goes away while it is still being loaded.
        if self.overflow_main.first_child().is_some() && *self.left_out.borrow() == left_out {
            return;
        }
        self.left_out.replace(left_out.clone());
        clear_box(&self.overflow_main);
        for ((group, _, _), ids) in self.groups.iter().zip(&more) {
            self.more_list(group, ids);
        }
        let mut listed_above = None;
        for (((group, _, _), left_out), only_more) in self.groups.iter().zip(left_out).zip(&more) {
            let (title, more, icon) = match *group {
                "text" => (
                    wordcraft_gnome::t!("Text"),
                    wordcraft_gnome::t!("More Text Options"),
                    "font-symbolic",
                ),
                "paragraph" => (
                    wordcraft_gnome::t!("Paragraph"),
                    wordcraft_gnome::t!("More Paragraph Options"),
                    "paragraph-symbolic",
                ),
                _ => (
                    wordcraft_gnome::t!("Elements"),
                    wordcraft_gnome::t!("More Element Options"),
                    "list-add-symbolic",
                ),
            };
            let listed = !left_out.is_empty();
            let more = (!only_more.is_empty()).then(|| self.list_row(icon, more, group));
            if !listed && more.is_none() {
                continue;
            }
            // Rows of "More Options" that follow each other are one list.
            if listed_above.is_some_and(|above| above || listed) {
                self.overflow_main
                    .append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            }
            listed_above = Some(listed);
            let section = gtk::Box::new(gtk::Orientation::Vertical, 2);
            section.set_widget_name(&format!("overflow-group-{group}"));
            if listed {
                let label = gtk::Label::new(Some(title));
                label.set_xalign(0.);
                label.set_margin_start(10);
                label.set_margin_top(4);
                label.add_css_class("dim-label");
                label.add_css_class("caption-heading");
                label.set_widget_name(&format!("overflow-section-{group}"));
                section.append(&label);
            }
            for id in left_out {
                section.append(&self.tool_row(group, &id, "overflow-tool"));
            }
            if let Some(more) = more {
                section.append(&more);
            }
            self.overflow_main.append(&section);
        }
        self.overflow_main
            .append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        self.follow_subject();
        let customize = menu_row(
            "emblem-system-symbolic",
            wordcraft_gnome::t!("Customize Toolbar…"),
            false,
        );
        customize.set_widget_name("overflow-customize-toolbar");
        let weak = self.ui.clone();
        customize.connect_clicked(move |_| {
            let Some(ui) = weak.upgrade().filter(|u| !u.closed.get()) else {
                return;
            };
            if let Some(tools) = ui.quick_tools.borrow().as_ref() {
                tools.overflow.popdown();
            }
            if let Some(host) = ui.host.upgrade() {
                let dialog = show_preferences(&host.window);
                dialog.set_visible_page_name("toolbar");
            }
        });
        self.overflow_main.append(&customize);
    }

    pub(super) fn root(&self) {
        self.root_at("main");
    }
    fn root_at(&self, page: &str) {
        self.list(page);
        self.fit_height();
        if let Some(pop) = self.overflow.popover() {
            pop.set_visible(false);
        }
        if let Some(owner) = self.overflow_pop.parent().and_downcast::<gtk::MenuButton>() {
            owner.set_popover(None::<&gtk::Popover>);
        }
        self.overflow.set_popover(Some(&self.overflow_pop));
        // The page is already chosen.
        self.opening.set(true);
        self.overflow.popup();
        self.opening.set(false);
    }
    pub(super) fn open_group(&self, group: &str, page: Option<&str>) {
        let Some(ui) = self.ui.upgrade().filter(|u| !u.closed.get()) else {
            return;
        };
        let Some((_, pop)) = self.origins.iter().find(|(key, _)| *key == group) else {
            return;
        };
        if group == "elements" && page.is_none() {
            self.root_at(group);
            return;
        }
        // Its Back button returns to the list it was opened from.
        let from_menu = format_dock::shown(&self.overflow_pop);
        let list = self
            .overflow_stack
            .visible_child_name()
            .filter(|_| from_menu)
            .unwrap_or_else(|| "main".into());
        if let Some(current) = self.overflow.popover() {
            current.set_visible(false);
        }
        pop.set_visible(false);
        if let Some(owner) = pop.parent().and_downcast::<gtk::MenuButton>() {
            owner.set_popover(None::<&gtk::Popover>);
        }
        // Restore any body leased by a context menu before preparing its page.
        ui.format_group.show(pop);
        let header = ui
            .format_group
            .entries
            .borrow()
            .iter()
            .find(|(p, _)| p.upgrade().as_ref() == Some(pop))
            .map(|(_, h)| h.clone())
            .unwrap();
        header.entry_page.replace(page.map(str::to_owned));
        let anchor = &self.overflow;
        if group == "elements" && !from_menu {
            header.parent_back.borrow_mut().take();
        } else {
            let weak = self.ui.clone();
            header.parent_back.replace(Some(Rc::new(move || {
                if let Some(ui) = weak.upgrade() {
                    if let Some(tools) = ui.quick_tools.borrow().as_ref() {
                        tools.root_at(&list);
                    }
                }
            })));
        }
        pop.set_pointing_to(None::<&gdk::Rectangle>);
        anchor.set_popover(Some(pop));
        match group {
            "text" => {
                let panel = ui.text_tools.borrow().as_ref().unwrap().clone();
                let transition = panel.stack.transition_type();
                panel
                    .stack
                    .set_transition_type(gtk::StackTransitionType::None);
                reset_entry_stack(&panel.stack, "main", "detail");
                if let Some(page) = page {
                    panel.page(page);
                } else {
                    panel.home();
                }
                panel.stack.set_transition_type(transition);
            }
            "paragraph" => {
                let panel = ui.paragraph.borrow().as_ref().unwrap().clone();
                let transition = panel.stack.transition_type();
                panel
                    .stack
                    .set_transition_type(gtk::StackTransitionType::None);
                reset_entry_stack(&panel.stack, "main", "detail");
                if let Some(page) = page {
                    panel.page(page);
                } else {
                    panel.home();
                }
                panel.stack.set_transition_type(transition);
            }
            _ => {
                let panel = ui.elements.borrow().as_ref().unwrap().clone();
                let transition = panel.stack.transition_type();
                panel
                    .stack
                    .set_transition_type(gtk::StackTransitionType::None);
                reset_entry_stack(&panel.stack, "home", "toc");
                if let Some(page) = page {
                    panel.requested_page.replace(Some(page.into()));
                    panel.prepare(page);
                } else {
                    panel.home();
                }
                panel.stack.set_transition_type(transition);
            }
        }
        self.filter_menus();
        self.opening.set(true);
        anchor.popup();
        self.opening.set(false);
    }

    pub(super) fn filter_menus(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        for (group, _, tools) in &self.groups {
            let placements = wordcraft_gnome::preferences::toolbar_placements(group);
            // The menu of an element is always whole.
            if *group == "elements" {
                continue;
            }
            let root = match *group {
                "paragraph" => ui
                    .paragraph
                    .borrow()
                    .as_ref()
                    .map(|p| p.stack.clone().upcast::<gtk::Widget>()),
                "text" => ui
                    .text_tools
                    .borrow()
                    .as_ref()
                    .map(|t| t.stack.clone().upcast::<gtk::Widget>()),
                _ => None,
            };
            if let Some(root) = root {
                for (id, _) in tools {
                    if let Some(row) = find_widget(&root, &format!("format-row-{group}-{id}")) {
                        let mode = placements.iter().find(|(key, _)| key == id).unwrap().1;
                        row.set_visible(mode == Placement::More);
                    }
                }
            }
        }
    }

    pub(super) fn sync(&self, ui: &Rc<Ui>, character: &serde_json::Value) {
        self.follow(ui);
        let current = ui.current.borrow();
        let style = current
            .as_ref()
            .and_then(|d| wordcraft_gnome::styles::current(&d.session));
        let name = current
            .as_ref()
            .and_then(|d| d.session.doc.styles.get(style.as_deref()?))
            .map(|s| s.name.as_str())
            .unwrap_or(wordcraft_gnome::t!("Mixed"));
        self.style_name.set_text(name);
        self.style_name.follow_tooltip(Some(name));
        if let Some(menu) = self
            .style_name
            .ancestor(gtk::MenuButton::static_type())
            .and_downcast::<gtk::MenuButton>()
        {
            menu.follow_tooltip(Some(name));
            accessible_name(
                &menu,
                &wordcraft_gnome::i18n::interpolate(
                    wordcraft_gnome::t!("{label}: {value}"),
                    &[
                        ("label", wordcraft_gnome::t!("Style").into()),
                        ("value", name.into()),
                    ],
                ),
            );
        }
        drop(current);
        for (group, _, tools) in &self.groups {
            if *group != "text" {
                continue;
            }
            let palette = ui
                .text_tools
                .borrow()
                .as_ref()
                .and_then(|t| t.palette.borrow().clone());
            if let Some(palette) = palette {
                for (id, widget) in tools {
                    let source = match id.as_str() {
                        "ink" => Some(&palette.ink),
                        "highlight" => Some(&palette.highlight),
                        _ => None,
                    };
                    if let Some(source) = source {
                        widget.follow_tooltip(source.tooltip_text().as_deref());
                    }
                }
            }
        }
        let mut shown = self.swatch_colors.borrow_mut();
        shown.resize(self.swatches.len(), "?".into());
        for ((key, swatch), shown) in self.swatches.iter().zip(shown.iter_mut()) {
            let saved = ui
                .text_tools
                .borrow()
                .as_ref()
                .and_then(|t| t.palette.borrow().clone())
                .map(|p| {
                    if *key == "ink" {
                        p.last_ink.borrow().clone()
                    } else {
                        p.last_highlight.borrow().clone()
                    }
                })
                .unwrap_or_default();
            if *shown == saved {
                continue;
            }
            shown.clone_from(&saved);
            let color = if saved.len() == 6 && saved.bytes().all(|b| b.is_ascii_hexdigit()) {
                format!("#{saved}")
            } else {
                saved.clone()
            };
            let rgb = gdk::RGBA::parse(&color)
                .ok()
                .map(|c| (c.red() as f64, c.green() as f64, c.blue() as f64));
            let none = *key == "highlight" && saved == "none";
            swatch.set_draw_func(move |w, c, width, height| {
                if let Some((r, g, b)) = rgb {
                    c.set_source_rgb(r, g, b);
                } else {
                    let color = w.color();
                    c.set_source_rgba(
                        color.red() as f64,
                        color.green() as f64,
                        color.blue() as f64,
                        color.alpha() as f64,
                    );
                }
                if none {
                    c.set_line_width(1.);
                    c.move_to(0., height as f64);
                    c.line_to(width as f64, 0.);
                    let _ = c.stroke();
                } else {
                    c.rectangle(0., 0., width as f64, height as f64);
                    let _ = c.fill();
                }
            });
            swatch.queue_draw();
        }
        for (group, _, tools) in &self.groups {
            for (id, widget) in tools {
                widget.set_sensitive(tool_actions::enabled(ui, group, id));
                if *group == "elements"
                    && (id.starts_with("image-")
                        || id.starts_with("table-")
                        || id.starts_with("cell-"))
                {
                    if !widget.is_sensitive() {
                        widget.follow_tooltip(Some(if id.starts_with("image-") {
                            wordcraft_gnome::t!("Select an image in the document to edit it.")
                        } else {
                            wordcraft_gnome::t!("Place the cursor in a table.")
                        }));
                    } else if let Some(tool) = wordcraft_gnome::toolbar::tools(group)
                        .iter()
                        .find(|tool| tool.id == id)
                    {
                        // It works now: say what it does, not what it needed.
                        widget.follow_tooltip(Some(tool.label));
                    }
                }
                if *group == "paragraph" && tool_actions::split_tool(group, id) {
                    let available = ui.paragraph.borrow().as_ref().is_some_and(|p| {
                        if id == "columns" {
                            p.last_columns.borrow().is_some()
                        } else {
                            p.groups.borrow().contains_key(id)
                        }
                    });
                    if let Some(body) = widget.first_child().and_downcast::<gtk::Button>() {
                        body.set_sensitive(available && tool_actions::enabled(ui, group, id));
                    }
                }
                if id == "language" {
                    if let Some(body) = find_widget(widget, "format-quick-language") {
                        body.set_sensitive(
                            ui.text_tools
                                .borrow()
                                .as_ref()
                                .is_some_and(|t| t.language_remembered()),
                        );
                    }
                }
                if id == "size" {
                    if let Some(spin) = find_widget(widget, "format-quick-size-input")
                        .and_downcast::<gtk::SpinButton>()
                        .filter(|s| !control_has_focus(s))
                    {
                        let old = ui.format_syncing.replace(true);
                        if let Some(size) = character["size"].as_f64() {
                            spin.set_value(size);
                        } else {
                            spin.set_text("");
                        }
                        ui.format_syncing.set(old);
                    }
                }
            }
        }
        let paragraph = selection_paragraph(ui);
        let remembered = ui
            .paragraph
            .borrow()
            .as_ref()
            .and_then(|p| p.groups.borrow().get("alignment").cloned());
        let alignment = remembered
            .as_ref()
            .and_then(|v| v["props"]["align"].as_str());
        let (icon, label) = match alignment {
            Some("left") => (
                "format-justify-left-symbolic",
                wordcraft_gnome::t!("Align Left"),
            ),
            Some("right") => (
                "format-justify-right-symbolic",
                wordcraft_gnome::t!("Align Right"),
            ),
            Some("center") => (
                "format-justify-center-symbolic",
                wordcraft_gnome::t!("Center"),
            ),
            Some("distribute") => (
                "format-justify-distribute-symbolic",
                wordcraft_gnome::t!("Distributed Alignment"),
            ),
            Some("justify") => (
                "format-justify-fill-symbolic",
                wordcraft_gnome::t!("Justify"),
            ),
            _ => ("format-justify-left-symbolic", wordcraft_gnome::t!("Mixed")),
        };
        if let Some(image) = self
            .alignment
            .child()
            .and_then(|w| w.downcast::<gtk::Overlay>().ok())
            .and_then(|w| w.child())
            .and_downcast::<gtk::Image>()
        {
            if image.icon_name().as_deref() != Some(icon) {
                image.set_icon_name(Some(icon));
            }
        }
        self.alignment
            .follow_tooltip(Some(&wordcraft_gnome::i18n::interpolate(
                wordcraft_gnome::t!("Alignment: {value}"),
                &[("value", label.into())],
            )));
        if let Some(tip) = self.alignment.tooltip_text() {
            accessible_name(&self.alignment, &tip);
        }
        let list = ui.current.borrow().as_ref().and_then(|d| {
            let p = d.session.doc.para_at(&d.session.sel.focus)?;
            let n = d.session.doc.styles.resolve_para(&p.props).numbering?;
            d.session.doc.numbering.level(n.num, n.level).map(|level| {
                format!("{:?}", level.format)
                    .to_lowercase()
                    .contains("bullet")
            })
        });
        let mixed_list = paragraph["_mixed"]
            .as_array()
            .is_some_and(|fields| fields.iter().any(|p| p == "numbering"));
        // Looking for each one from the top would walk every row dozens of times per key.
        let rows = named_widgets(
            &self.overflow_stack,
            &["overflow-state-", "overflow-tool-", "more-tool-"],
        );
        for (button, marker, key) in &self.toggles {
            let (active, mixed) = match *key {
                "bullets" => (list == Some(true), mixed_list),
                "numbering" => (list == Some(false), mixed_list),
                "strike" => (
                    character["strike"] == true || character["doubleStrike"] == true,
                    character["strike"].is_null() || character["doubleStrike"].is_null(),
                ),
                "superscript" => (
                    character["vertAlign"] == "superscript",
                    character["vertAlign"].is_null(),
                ),
                "underline" => (
                    character[*key].as_str().is_some_and(|v| v != "none"),
                    character[*key].is_null(),
                ),
                "keepNext" | "keepLines" | "pageBreakBefore" | "widowControl" => {
                    (paragraph[*key] == true, paragraph[*key].is_null())
                }
                "marks" => (
                    ui.current
                        .borrow()
                        .as_ref()
                        .is_some_and(|d| d.session.view.marks),
                    false,
                ),
                "text-border" => (character["border"].is_object(), false),
                "image-caption" | "table-caption" | "image-move" | "image-decorative" => {
                    let c = tool_actions::source_widget(ui, key).and_downcast::<gtk::CheckButton>();
                    (
                        c.as_ref().is_some_and(|c| c.is_active()),
                        c.as_ref().is_some_and(|c| c.is_inconsistent()),
                    )
                }
                _ => (
                    character[*key].as_bool().unwrap_or(false),
                    character[*key].is_null(),
                ),
            };
            if let Ok(toggle) = button.clone().downcast::<gtk::ToggleButton>() {
                toggle.set_active(active && !mixed);
            } else if active && !mixed {
                button.set_state_flags(gtk::StateFlags::CHECKED, false);
            } else {
                button.unset_state_flags(gtk::StateFlags::CHECKED);
            }
            marker.set_visible(mixed);
            if let Some(split) = button.parent().and_downcast::<adw::SplitButton>() {
                if active && !mixed {
                    split.add_css_class("split-active");
                } else {
                    split.remove_css_class("split-active");
                }
            }
            for group in ["text", "paragraph"] {
                if let Some(status) = rows
                    .get(&format!("overflow-state-{group}-{key}"))
                    .and_then(|w| w.downcast_ref::<gtk::Label>())
                {
                    status.set_text(if mixed {
                        "−"
                    } else if active {
                        "✓"
                    } else {
                        ""
                    });
                }
                for list in ["overflow", "more"] {
                    let name = format!("{list}-tool-{group}-{key}");
                    if let Some(proxy) = rows.get(&name) {
                        proxy.update_state(&[gtk::accessible::State::Pressed(if mixed {
                            gtk::AccessibleTristate::Mixed
                        } else if active {
                            gtk::AccessibleTristate::True
                        } else {
                            gtk::AccessibleTristate::False
                        })]);
                    }
                }
            }
            button.update_state(&[gtk::accessible::State::Pressed(if mixed {
                gtk::AccessibleTristate::Mixed
            } else if active {
                gtk::AccessibleTristate::True
            } else {
                gtk::AccessibleTristate::False
            })]);
        }
    }
}

pub(super) fn install_quick_tools(
    ui: &Rc<Ui>,
    formats: &gtk::Box,
    style: &gtk::MenuButton,
    paragraph: &gtk::MenuButton,
    text: &gtk::MenuButton,
    elements: &Rc<ElementsPanel>,
) -> Rc<QuickTools> {
    for menu in [style, paragraph, text, &elements.menu] {
        formats.remove(menu);
    }
    formats.set_spacing(6);
    let style_group = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    style_group.set_widget_name("format-style-group");
    style_group.set_width_request(184);
    style_group.set_hexpand(false);
    style.remove_css_class("flat");
    style.set_has_frame(true);
    style.add_css_class("raised");
    style.remove_css_class("image-button");
    style.set_label("Normal");
    style.set_always_show_arrow(true);
    style.set_hexpand(true);
    let style_name = first_label(style.upcast_ref()).expect("native style dropdown label");
    style_name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    style_name.set_max_width_chars(16);
    style_name.set_width_chars(16);
    style_group.append(style);
    formats.append(&style_group);
    let paragraph_group = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let text_group = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let elements_group = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let mut separators = Vec::new();
    for (group, name) in [
        (&text_group, "text"),
        (&paragraph_group, "paragraph"),
        (&elements_group, "elements"),
    ] {
        let separator = gtk::Separator::new(gtk::Orientation::Vertical);
        formats.append(&separator);
        separators.push(separator);
        group.set_widget_name(&format!("format-{name}-group"));
        formats.append(group);
    }
    let mut groups = Vec::new();
    let mut toggles = Vec::new();
    let mut alignment = None;
    let mut swatches = Vec::new();
    for (group, container) in [
        ("text", &text_group),
        ("paragraph", &paragraph_group),
        ("elements", &elements_group),
    ] {
        let shortcuts = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        container.append(&shortcuts);
        let mut tools = Vec::new();
        for tool in wordcraft_gnome::toolbar::tools(group) {
            let widget: gtk::Widget = if group == "text"
                && matches!(tool.id, "bold" | "italic" | "underline" | "strike")
            {
                let command = match tool.id {
                    "bold" => "format.bold",
                    "italic" => "format.italic",
                    "underline" => "format.underline",
                    "strike" => "format.strikethrough",
                    _ => "format.superscript",
                };
                if matches!(tool.id, "underline" | "strike") {
                    let split = adw::SplitButton::new();
                    split.add_css_class("flat");
                    split.add_css_class("image-button");
                    split.add_css_class("leaf-format-split");
                    split.set_valign(gtk::Align::Center);
                    split.set_direction(gtk::ArrowType::Up);
                    // The documented native hierarchy is the same as Undo.
                    let body = split
                        .first_child()
                        .unwrap()
                        .downcast::<gtk::Button>()
                        .unwrap();
                    let options = body
                        .next_sibling()
                        .unwrap()
                        .next_sibling()
                        .unwrap()
                        .downcast::<gtk::MenuButton>()
                        .unwrap();
                    options.set_widget_name(&format!("format-quick-{}-options", tool.id));
                    let label = wordcraft_gnome::i18n::interpolate(
                        wordcraft_gnome::t!("Options for {label}"),
                        &[("label", tool.label.into())],
                    );
                    accessible_name(&options, &label);
                    options.set_tooltip_text(Some(&label));
                    connect_picker(
                        ui,
                        &options,
                        if group == "paragraph" {
                            paragraph
                        } else {
                            text
                        },
                        group,
                        Some(tool.id),
                    );
                    toggles.push(shortcut(ui, body, tool.icon, tool.label, tool.id, command));
                    split.upcast()
                } else {
                    let toggle = gtk::ToggleButton::new();
                    toggle.add_css_class("flat");
                    let item = shortcut(
                        ui,
                        toggle.clone().upcast(),
                        tool.icon,
                        tool.label,
                        tool.id,
                        command,
                    );
                    toggles.push(item);
                    toggle.upcast()
                }
            } else if tool_actions::split_tool(group, tool.id) {
                let split = adw::SplitButton::new();
                split.add_css_class("flat");
                split.add_css_class("image-button");
                split.add_css_class("leaf-format-split");
                split.set_direction(gtk::ArrowType::Up);
                split.set_valign(gtk::Align::Center);
                let body = split
                    .first_child()
                    .unwrap()
                    .downcast::<gtk::Button>()
                    .unwrap();
                let options = split
                    .last_child()
                    .unwrap()
                    .downcast::<gtk::MenuButton>()
                    .unwrap();
                body.set_widget_name(&format!("format-quick-{}", tool.id));
                body.set_tooltip_text(Some(tool.label));
                accessible_name(&body, tool.label);
                let icon = gtk::Overlay::new();
                icon.set_child(Some(&gtk::Image::from_icon_name(tool.icon)));
                if matches!(tool.id, "ink" | "highlight") {
                    let swatch = gtk::DrawingArea::new();
                    swatch.set_widget_name(&format!("format-quick-{}-swatch", tool.id));
                    swatch.set_content_width(16);
                    swatch.set_content_height(3);
                    swatch.set_valign(gtk::Align::End);
                    icon.add_overlay(&swatch);
                    swatches.push((tool.id, swatch));
                }
                body.set_child(Some(&icon));
                let (weak, id) = (Rc::downgrade(ui), tool.id);
                let group = group;
                body.connect_clicked(move |_| {
                    if let Some(ui) = weak.upgrade() {
                        tool_actions::activate(&ui, group, id);
                    }
                });
                if group == "paragraph" && tool.id == "alignment" {
                    alignment = Some(body.clone());
                }
                options.set_widget_name(&format!("format-quick-{}-options", tool.id));
                let label = wordcraft_gnome::i18n::interpolate(
                    wordcraft_gnome::t!("Options for {label}"),
                    &[("label", tool.label.into())],
                );
                accessible_name(&options, &label);
                options.set_tooltip_text(Some(&label));
                connect_picker(
                    ui,
                    &options,
                    if group == "paragraph" {
                        paragraph
                    } else {
                        text
                    },
                    group,
                    Some(tool.id),
                );
                split.upcast()
            } else if group == "text" && tool.id == "size" {
                let control = tool_actions::sizing_control(ui);
                control.set_widget_name("format-quick-size");
                control.upcast()
            } else if tool_actions::direct(group, tool.id) {
                let button =
                    icon_button(tool.icon, tool.label, &format!("format-quick-{}", tool.id));
                let (weak, group, id) = (Rc::downgrade(ui), group, tool.id);
                button.connect_clicked(move |_| {
                    if let Some(ui) = weak.upgrade() {
                        tool_actions::activate(&ui, group, id);
                    }
                });
                if tool_actions::toggle_command(group, tool.id).is_some()
                    || (group == "elements"
                        && matches!(
                            tool.id,
                            "image-caption" | "table-caption" | "image-move" | "image-decorative"
                        ))
                {
                    let mixed = gtk::Label::new(Some("−"));
                    mixed.set_visible(false);
                    let icon = gtk::Overlay::new();
                    icon.set_child(Some(&gtk::Image::from_icon_name(tool.icon)));
                    icon.add_overlay(&mixed);
                    mixed.set_halign(gtk::Align::End);
                    mixed.set_valign(gtk::Align::End);
                    button.replace_label(Some(&icon));
                    toggles.push((button.clone(), mixed, tool.id));
                }
                button.upcast()
            } else {
                let button = gtk::MenuButton::new();
                button.set_widget_name(&format!("format-quick-{}", tool.id));
                button.add_css_class("flat");
                button.set_has_frame(false);
                button.set_direction(gtk::ArrowType::Up);
                button.set_tooltip_text(Some(tool.label));
                accessible_name(&button, tool.label);

                let content = gtk::Box::new(gtk::Orientation::Horizontal, 2);
                let image = gtk::Image::from_icon_name(tool.icon);
                if group == "text" && matches!(tool.id, "ink" | "highlight") {
                    let icon = gtk::Overlay::new();
                    icon.set_child(Some(&image));
                    let swatch = gtk::DrawingArea::new();
                    swatch.set_widget_name(&format!("format-quick-{}-swatch", tool.id));
                    swatch.set_content_width(16);
                    swatch.set_content_height(3);
                    swatch.set_valign(gtk::Align::End);
                    icon.add_overlay(&swatch);
                    swatches.push((tool.id, swatch));
                    content.append(&icon);
                } else {
                    content.append(&image);
                }
                let arrow = gtk::Image::from_icon_name("pan-up-symbolic");
                arrow.set_pixel_size(16);
                content.append(&arrow);
                button.set_child(Some(&content));
                let model = (group == "elements").then(|| elements_submenu(tool.id));
                if let Some(model) = model.flatten() {
                    button.set_menu_model(Some(&model));
                } else if let Some(source) =
                    tool_actions::source_widget(ui, tool.id).and_downcast::<gtk::MenuButton>()
                {
                    connect_existing_picker(ui, &button, &source, tool.id);
                } else {
                    connect_picker(
                        ui,
                        &button,
                        if group == "paragraph" {
                            paragraph
                        } else if group == "text" {
                            text
                        } else {
                            &elements.menu
                        },
                        group,
                        Some(tool.id),
                    );
                }
                button.upcast()
            };
            shortcuts.append(&widget);
            tools.push((tool.id.to_owned(), widget));
        }
        groups.push((group, shortcuts, tools));
    }
    let origins = vec![
        ("text", text.popover().unwrap()),
        ("paragraph", paragraph.popover().unwrap()),
        ("elements", elements.pop.clone()),
    ];
    // Existing internal category launchers (including keyboard/demo callers)
    // route to the one visible anchor; they no longer occupy toolbar slots.
    for (menu, group) in [
        (text, "text"),
        (paragraph, "paragraph"),
        (&elements.menu, "elements"),
    ] {
        let weak = Rc::downgrade(ui);
        menu.set_create_popup_func(move |_| {
            if let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) {
                if let Some(tools) = ui.quick_tools.borrow().as_ref() {
                    tools.open_group(group, None);
                }
            }
        });
    }
    let overflow = gtk::MenuButton::new();
    overflow.set_widget_name("format-overflow-menu");
    overflow.set_icon_name("view-more-symbolic");
    overflow.set_direction(gtk::ArrowType::Up);
    overflow.add_css_class("flat");
    accessible_name(
        &overflow,
        wordcraft_gnome::t!("Elements and More Formatting"),
    );
    let pop = gtk::Popover::new();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    pop.add_css_class("plain-rows");
    let header = format_popover_header(
        &pop,
        &root,
        wordcraft_gnome::t!("Formatting"),
        &ui.format_group,
    );
    header.home();
    header.hide_floating();
    let main = gtk::Box::new(gtk::Orientation::Vertical, 6);
    main.set_width_request(290);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_propagate_natural_height(true);
    let stack = gtk::Stack::new();
    stack.set_vhomogeneous(false);
    stack.set_hhomogeneous(false);
    stack.add_named(&main, Some("main"));
    scroll.set_child(Some(&stack));
    root.append(&scroll);
    pop.set_child(Some(&root));
    overflow.set_popover(Some(&pop));
    let weak = Rc::downgrade(ui);
    pop.connect_show(move |_| {
        if let Some(ui) = weak.upgrade() {
            if let Some(tools) = ui.quick_tools.borrow().as_ref() {
                tools.sync(&ui, &selection_character(&ui));
            }
        }
    });
    ui.format_buttons.borrow_mut().push(overflow.clone());
    // Only the shortcuts scroll. The single menu stays fixed at the far right.
    let fixed = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let scroll_bar = gtk::ScrolledWindow::new();
    scroll_bar.set_widget_name("format-pinned-scroll");
    scroll_bar.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
    scroll_bar.set_hexpand(true);
    scroll_bar.set_min_content_width(0);
    scroll_bar.set_propagate_natural_width(false);
    ui.format_toolbar.set_min_content_width(0);
    ui.format_toolbar.set_propagate_natural_width(false);
    ui.format_toolbar.set_child(None::<&gtk::Widget>);
    scroll_bar.set_child(Some(&formats.parent().unwrap()));
    // An ordinary wheel moves the tools too: there is nothing to scroll up or down.
    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = scroll_bar.downgrade();
    wheel.connect_scroll(move |_, _, dy| {
        let Some(place) = weak.upgrade().map(|bar| bar.hadjustment()) else {
            return glib::Propagation::Proceed;
        };
        if place.upper() <= place.page_size() {
            return glib::Propagation::Proceed;
        }
        place.set_value(place.value() + dy * 40.);
        glib::Propagation::Stop
    });
    scroll_bar.add_controller(wheel);
    fixed.append(&scroll_bar);
    fixed.append(&overflow);
    ui.format_toolbar
        .set_policy(gtk::PolicyType::Never, gtk::PolicyType::Never);
    ui.format_toolbar.set_child(Some(&fixed));
    // Prepare the common page on the next activation, after GTK has finished
    // closing the previous surface. Never reparent from a closed idle callback.
    let weak = Rc::downgrade(ui);
    overflow.set_create_popup_func(move |button| {
        let Some(ui) = weak.upgrade().filter(|u| !u.closed.get()) else {
            return;
        };
        let Some(tools) = ui.quick_tools.borrow().as_ref().cloned() else {
            return;
        };
        if tools.opening.get() || ui.format_reflowing.get() {
            return;
        }
        if let Some(current) = button.popover() {
            if current != tools.overflow_pop {
                current.set_visible(false);
                button.set_popover(Some(&tools.overflow_pop));
            }
        } else {
            button.set_popover(Some(&tools.overflow_pop));
        }
        tools.list("main");
        tools.fit_height();
    });
    Rc::new(QuickTools {
        style_name,
        alignment: alignment.unwrap(),
        ui: Rc::downgrade(ui),
        width: Cell::new(0),
        left_out: RefCell::default(),
        subject: Cell::default(),
        separators,
        opening: Cell::new(false),
        groups,
        toggles,
        swatches,
        swatch_colors: RefCell::default(),
        overflow,
        overflow_pop: pop,
        overflow_main: main,
        overflow_header: header,
        overflow_stack: stack,
        origins,
    })
}

// GtkStack can retain an interrupted transition when reopening the same page.
// Finish it while the popover is hidden; nested navigation keeps its animation.
fn reset_entry_stack(stack: &gtk::Stack, root: &str, alternate: &str) {
    if stack.is_transition_running() && stack.visible_child_name().as_deref() == Some(root) {
        stack.set_visible_child_full(alternate, gtk::StackTransitionType::None);
    }
    stack.set_visible_child_full(root, gtk::StackTransitionType::None);
}

pub(super) fn first_label(root: &gtk::Widget) -> Option<gtk::Label> {
    if let Ok(label) = root.clone().downcast::<gtk::Label>() {
        return Some(label);
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if let Some(label) = first_label(&widget) {
            return Some(label);
        }
    }
    None
}

// Each launcher is a native MenuButton. Its factory adopts the existing shared
// popover, so GTK owns the correct open state, anchor and second-click dismissal.
// https://docs.gtk.org/gtk4/method.MenuButton.set_create_popup_func.html
fn connect_picker(
    ui: &Rc<Ui>,
    button: &gtk::MenuButton,
    menu: &gtk::MenuButton,
    group: &'static str,
    page: Option<&'static str>,
) {
    let Some(pop) = menu.popover() else { return };
    let (weak, pop) = (Rc::downgrade(ui), pop.downgrade());
    button.set_create_popup_func(move |button| {
        let (Some(ui), Some(pop)) = (weak.upgrade().filter(|u| !u.closed.get()), pop.upgrade())
        else {
            return;
        };
        // The panel is already prepared, at the page that was asked for.
        if ui
            .quick_tools
            .borrow()
            .as_ref()
            .is_some_and(|tools| tools.opening.get())
        {
            return;
        }
        if let Some(owner) = pop.parent().and_downcast::<gtk::MenuButton>() {
            if owner != *button {
                pop.set_visible(false);
                owner.set_popover(None::<&gtk::Popover>);
            }
        }
        if ui.format_reflowing.get() && pop.parent().as_ref() == Some(button.upcast_ref()) {
            return;
        }
        pop.set_pointing_to(None::<&gdk::Rectangle>);
        if pop.parent().as_ref() != Some(button.upcast_ref()) {
            button.set_popover(Some(&pop));
        }
        let header = ui
            .format_group
            .entries
            .borrow()
            .iter()
            .find(|(p, _)| p.upgrade().as_ref() == Some(&pop))
            .map(|(_, h)| h.clone());
        if let Some(header) = header {
            header.parent_back.borrow_mut().take();
            header.entry_page.replace(page.map(str::to_owned));
        }
        // Existing show handlers prepare overflow home; doing it twice can
        // start a second stack transition when the popup is reopened.
        if page.is_none() && group != "elements" {
            return;
        }
        match group {
            "paragraph" => {
                if let Some(panel) = ui.paragraph.borrow().clone() {
                    let transition = panel.stack.transition_type();
                    panel
                        .stack
                        .set_transition_type(gtk::StackTransitionType::None);
                    reset_entry_stack(&panel.stack, "main", "detail");
                    if let Some(page) = page {
                        panel.page(page);
                    } else {
                        panel.home();
                    }
                    panel.stack.set_transition_type(transition);
                }
            }
            "text" => {
                if let Some(panel) = ui.text_tools.borrow().clone() {
                    let transition = panel.stack.transition_type();
                    panel
                        .stack
                        .set_transition_type(gtk::StackTransitionType::None);
                    reset_entry_stack(&panel.stack, "main", "detail");
                    if let Some(page) = page {
                        panel.page(page);
                    } else {
                        panel.home();
                    }
                    panel.stack.set_transition_type(transition);
                }
            }
            _ => {
                if let Some(panel) = ui.elements.borrow().clone() {
                    let transition = panel.stack.transition_type();
                    panel
                        .stack
                        .set_transition_type(gtk::StackTransitionType::None);
                    reset_entry_stack(&panel.stack, "home", "toc");
                    if let Some(page) = page {
                        panel.prepare(page);
                    } else if let Some(page) = panel.requested_page.take() {
                        panel.prepare(&page);
                    } else {
                        panel.home();
                    }
                    panel.stack.set_transition_type(transition);
                }
            }
        }
    });
    if page.is_some() {
        ui.format_buttons.borrow_mut().push(button.clone());
    }
}

/// Open a category at the common native anchor (also used by keyboard actions).
pub(super) fn open_group(ui: &Rc<Ui>, group: &str, page: Option<&str>) -> gtk::MenuButton {
    let tools = ui.quick_tools.borrow().as_ref().unwrap().clone();
    tools.open_group(group, page);
    tools.overflow.clone()
}
pub(super) fn group_pop(ui: &Ui, group: &str) -> gtk::Popover {
    ui.quick_tools
        .borrow()
        .as_ref()
        .unwrap()
        .origins
        .iter()
        .find(|(key, _)| *key == group)
        .unwrap()
        .1
        .clone()
}

fn connect_existing_picker(
    ui: &Rc<Ui>,
    button: &gtk::MenuButton,
    source: &gtk::MenuButton,
    id: &'static str,
) {
    let Some(pop) = source.popover() else { return };
    for launcher in [button, source] {
        let (weak, pop) = (Rc::downgrade(ui), pop.clone());
        launcher.set_create_popup_func(move |launcher| {
            let Some(ui) = weak
                .upgrade()
                .filter(|u| tool_actions::enabled(u, "elements", id))
            else {
                return;
            };
            if pop.parent().as_ref() != Some(launcher.upcast_ref()) {
                pop.set_visible(false);
                if let Some(old) = pop.parent().and_downcast::<gtk::MenuButton>() {
                    old.set_popover(None::<&gtk::Popover>);
                }
                launcher.set_popover(Some(&pop));
            }
            let _ = ui;
        });
    }
}
