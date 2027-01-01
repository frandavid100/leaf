//! Citing sources: what a citation says, the document's sources and the form of each.
use super::*;
use wordcraft_doc::Source;
use wordcraft_engine::cmd::citations::{CiteRef, arrange, citation_text};
use wordcraft_gnome::citations;

pub(super) fn install_citation_actions(host: &Rc<Workspace>) {
    window_action(host, "insert-citation", |h| {
        if let Some(ui) = selected_ui(h) {
            Sources::open(&ui, Purpose::Insert);
        }
    });
    window_action(host, "edit-citation", |h| {
        if let Some(ui) = selected_ui(h) {
            Sources::open(&ui, Purpose::Edit);
        }
    });
    window_action(host, "manage-sources", |h| {
        if let Some(ui) = selected_ui(h) {
            Sources::open(&ui, Purpose::Manage);
        }
    });
    for (name, action) in [
        (
            "insert-bibliography",
            citations::insert_bibliography as fn(&mut Session) -> Result<(), String>,
        ),
        ("update-bibliography", citations::update),
    ] {
        window_action(host, name, move |h| {
            if let Some(ui) = selected_ui(h) {
                super::references::reference_action(&ui, action);
            }
        });
    }
}

/// The style of the document's citations, for the panel of the Citation element.
pub(super) fn style_row(ui: &Rc<Ui>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.set_margin_start(9);
    let label = gtk::Label::new(Some(wordcraft_gnome::t!("Style")));
    label.set_xalign(0.);
    label.set_hexpand(true);
    row.append(&label);
    let styles = citations::styles();
    let (current, foreign) = ui
        .current
        .borrow()
        .as_ref()
        .map_or((String::new(), None), |doc| {
            (
                doc.session.bib_style.clone(),
                citations::foreign_style(&doc.session),
            )
        });
    // The style of someone else's that the document has goes first, until another is chosen.
    let own = usize::from(foreign.is_some());
    let mut names: Vec<&str> = foreign.iter().map(String::as_str).collect();
    names.extend(styles.iter().map(|(_, label)| label.as_str()));
    let choice = gtk::DropDown::from_strings(&names);
    choice.set_widget_name("citation-style");
    choice.set_selected(if own == 1 {
        0
    } else {
        styles
            .iter()
            .position(|(name, _)| *name == current)
            .unwrap_or(0) as u32
    });
    accessible_name(&choice, wordcraft_gnome::t!("Citation Style"));
    let weak = Rc::downgrade(ui);
    choice.connect_selected_notify(move |choice| {
        let (Some(ui), Some(index)) = (
            weak.upgrade(),
            (choice.selected() as usize).checked_sub(own),
        ) else {
            return;
        };
        if let Some((name, _)) = citations::styles().get(index) {
            tools_change(&ui, |s| citations::set_style(s, name));
        }
    });
    row.append(&choice);
    row
}

#[derive(Clone, Copy, PartialEq)]
enum Purpose {
    Insert,
    Edit,
    Manage,
}

/// The document's sources in a dialog: to choose those of a citation, or to change them.
struct Sources {
    ui: std::rc::Weak<Ui>,
    purpose: Purpose,
    dialog: adw::Dialog,
    pages: adw::NavigationView,
    search: gtk::SearchEntry,
    list: gtk::ListBox,
    empty: gtk::Label,
    chosen: RefCell<Vec<CiteRef>>,
    hide_author: gtk::CheckButton,
    preview: gtk::Label,
    apply: gtk::Button,
}

impl Sources {
    fn open(ui: &Rc<Ui>, purpose: Purpose) {
        let (title, apply) = match purpose {
            Purpose::Insert => (
                wordcraft_gnome::t!("Insert Citation"),
                wordcraft_gnome::t!("Insert"),
            ),
            Purpose::Edit => (
                wordcraft_gnome::t!("Edit Citation"),
                wordcraft_gnome::t!("Apply"),
            ),
            Purpose::Manage => (wordcraft_gnome::t!("Sources"), ""),
        };
        let chosen = match (purpose, ui.current.borrow().as_ref()) {
            (Purpose::Edit, Some(doc)) => match citations::at_caret(&doc.session) {
                Some(field) => field.items,
                None => return,
            },
            _ => Vec::new(),
        };
        let dialog = adw::Dialog::builder()
            .title(title)
            .content_width(480)
            .content_height(540)
            .build();
        let view = ToolbarView::new();
        let header = HeaderBar::new();
        let button = gtk::Button::with_label(apply);
        button.add_css_class("suggested-action");
        button.set_widget_name("citation-apply");
        if purpose != Purpose::Manage {
            header.set_show_end_title_buttons(false);
            let cancel = gtk::Button::with_label(wordcraft_gnome::t!("Cancel"));
            let weak = dialog.downgrade();
            cancel.connect_clicked(move |_| {
                if let Some(dialog) = weak.upgrade() {
                    dialog.close();
                }
            });
            header.pack_start(&cancel);
            header.pack_end(&button);
        }
        view.add_top_bar(&header);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
        for set in [
            gtk::Widget::set_margin_top,
            gtk::Widget::set_margin_bottom,
            gtk::Widget::set_margin_start,
            gtk::Widget::set_margin_end,
        ] {
            set(content.upcast_ref(), 12);
        }
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some(wordcraft_gnome::t!("Search Sources")));
        content.append(&search);
        let list = gtk::ListBox::new();
        list.set_widget_name("citation-sources");
        list.set_selection_mode(gtk::SelectionMode::None);
        list.add_css_class("boxed-list");
        list.set_valign(gtk::Align::Start);
        let empty = gtk::Label::new(Some(wordcraft_gnome::t!("The document has no sources")));
        empty.add_css_class("dim-label");
        empty.set_margin_top(24);
        empty.set_margin_bottom(24);
        let scrolled = gtk::Box::new(gtk::Orientation::Vertical, 0);
        // The shadow around the list needs the room.
        scrolled.set_margin_top(3);
        scrolled.set_margin_bottom(3);
        scrolled.set_margin_start(3);
        scrolled.set_margin_end(3);
        scrolled.append(&list);
        scrolled.append(&empty);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_vexpand(true);
        scroll.set_child(Some(&scrolled));
        content.append(&scroll);
        view.set_content(Some(&content));

        let bottom = gtk::Box::new(gtk::Orientation::Vertical, 12);
        bottom.set_margin_top(12);
        bottom.set_margin_bottom(12);
        bottom.set_margin_start(12);
        bottom.set_margin_end(12);
        let preview = gtk::Label::new(None);
        preview.set_widget_name("citation-preview");
        preview.set_wrap(true);
        preview.set_xalign(0.);
        preview.set_selectable(false);
        let hide_author = gtk::CheckButton::with_label(wordcraft_gnome::t!("Leave Out the Author"));
        if purpose != Purpose::Manage {
            bottom.append(&preview);
            bottom.append(&hide_author);
        }
        let add = gtk::Button::with_label(wordcraft_gnome::t!("New Source…"));
        add.set_widget_name("citation-new-source");
        bottom.append(&add);
        view.add_bottom_bar(&bottom);

        let pages = adw::NavigationView::new();
        pages.add(&adw::NavigationPage::new(&view, title));
        dialog.set_child(Some(&pages));
        let authored = ui
            .current
            .borrow()
            .as_ref()
            .is_some_and(|doc| citations::shows_author(&doc.session));
        hide_author.set_sensitive(authored);
        hide_author.set_active(!chosen.is_empty() && chosen.iter().all(|item| item.no_author));
        let sources = Rc::new(Self {
            ui: Rc::downgrade(ui),
            purpose,
            dialog,
            pages,
            search,
            list,
            empty,
            chosen: RefCell::new(chosen),
            hide_author,
            preview,
            apply: button,
        });
        sources.fill();
        let weak = Rc::downgrade(&sources);
        sources.search.connect_search_changed(move |_| {
            if let Some(sources) = weak.upgrade() {
                sources.fill();
            }
        });
        let weak = Rc::downgrade(&sources);
        sources.hide_author.connect_toggled(move |check| {
            if let Some(sources) = weak.upgrade() {
                for item in sources.chosen.borrow_mut().iter_mut() {
                    item.no_author = check.is_active();
                }
                sources.refresh();
            }
        });
        // The dialog holds its state while it is open.
        let held = RefCell::new(Some(sources.clone()));
        sources.dialog.connect_closed(move |_| {
            held.borrow_mut().take();
        });
        let weak = Rc::downgrade(&sources);
        add.connect_clicked(move |_| {
            if let Some(sources) = weak.upgrade() {
                sources.form(None);
            }
        });
        let weak = Rc::downgrade(&sources);
        sources.apply.connect_clicked(move |_| {
            if let Some(sources) = weak.upgrade() {
                sources.cite();
            }
        });
        if let Some(host) = ui.host.upgrade() {
            sources.dialog.present(Some(&host.window));
        }
        // Without sources, the first thing is to write one.
        if sources.entries().is_empty() {
            sources.form(None);
        }
    }

    fn entries(&self) -> Vec<citations::Entry> {
        let Some(ui) = self.ui.upgrade() else {
            return Vec::new();
        };
        let current = ui.current.borrow();
        current
            .as_ref()
            .map_or(Vec::new(), |doc| citations::entries(&doc.session))
    }

    fn cite(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let items = self.chosen.borrow().clone();
        let edit = self.purpose == Purpose::Edit;
        if tools_change(&ui, |s| citations::cite(s, &items, edit)) {
            self.dialog.close();
            ui.document_box.grab_focus();
            caret_ensure_visible(&ui);
        }
    }

    /// The sources go in the order of the style, whatever order they were chosen in.
    fn arrange(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if let Some(doc) = ui.current.borrow().as_ref() {
            arrange(&doc.session, &mut self.chosen.borrow_mut());
        }
    }

    /// What the citation says with what is chosen.
    fn refresh(&self) {
        let chosen = self.chosen.borrow();
        self.apply.set_sensitive(!chosen.is_empty());
        let Some(ui) = self.ui.upgrade() else { return };
        let current = ui.current.borrow();
        let text = current
            .as_ref()
            .filter(|_| !chosen.is_empty())
            .map(|doc| citation_text(&doc.session, &chosen));
        match text {
            Some(text) => {
                self.preview.set_text(&text);
                self.preview.remove_css_class("dim-label");
            }
            None => {
                self.preview
                    .set_text(wordcraft_gnome::t!("Choose one or several sources"));
                self.preview.add_css_class("dim-label");
            }
        }
    }

    fn fill(self: &Rc<Self>) {
        self.list.remove_all();
        let entries = self.entries();
        self.search.set_visible(entries.len() > 5);
        let wanted = self.search.text().to_lowercase();
        let mut shown = 0;
        for entry in &entries {
            let text = format!("{} {}", entry.title, entry.detail).to_lowercase();
            if !wanted.split_whitespace().all(|word| text.contains(word)) {
                continue;
            }
            shown += 1;
            self.list.append(&self.row(entry));
        }
        self.list.set_visible(shown > 0);
        self.empty.set_visible(shown == 0);
        self.empty.set_text(if entries.is_empty() {
            wordcraft_gnome::t!("The document has no sources")
        } else {
            wordcraft_gnome::t!("No Sources Found")
        });
        self.refresh();
    }

    fn row(self: &Rc<Self>, entry: &citations::Entry) -> adw::ActionRow {
        let row = adw::ActionRow::new();
        row.set_use_markup(false);
        row.set_title_lines(2);
        let (title, detail) = match entry.title.is_empty() {
            true => (entry.detail.as_str(), ""),
            false => (entry.title.as_str(), entry.detail.as_str()),
        };
        row.set_title(title);
        let uncited = self.purpose == Purpose::Manage && entry.cited == 0;
        let subtitle = [detail, wordcraft_gnome::t!("Not cited")];
        let subtitle: Vec<&str> = subtitle
            .into_iter()
            .take(1 + usize::from(uncited))
            .filter(|text| !text.is_empty())
            .collect();
        row.set_subtitle(&subtitle.join(" · "));
        let weak = Rc::downgrade(self);
        let tag = entry.tag.clone();
        let edit = move || {
            if let Some(sources) = weak.upgrade() {
                sources.form(Some(&tag));
            }
        };
        if self.purpose == Purpose::Manage {
            let remove = gtk::Button::from_icon_name("user-trash-symbolic");
            remove.add_css_class("flat");
            remove.set_valign(gtk::Align::Center);
            remove.set_sensitive(entry.cited == 0);
            remove.set_tooltip_text(Some(wordcraft_gnome::t!("Remove Source")));
            accessible_name(&remove, wordcraft_gnome::t!("Remove Source"));
            let (weak, tag) = (Rc::downgrade(self), entry.tag.clone());
            remove.connect_clicked(move |_| {
                let Some(sources) = weak.upgrade() else {
                    return;
                };
                if let Some(ui) = sources.ui.upgrade() {
                    tools_change(&ui, |s| citations::remove_source(s, &tag));
                }
                sources.fill();
            });
            row.add_suffix(&remove);
            row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
            row.set_activatable(true);
            row.connect_activated(move |_| edit());
            return row;
        }
        let at = self
            .chosen
            .borrow()
            .iter()
            .position(|item| item.tag == entry.tag);
        let check = gtk::CheckButton::new();
        check.set_valign(gtk::Align::Center);
        check.set_active(at.is_some());
        row.add_prefix(&check);
        row.set_activatable_widget(Some(&check));
        let pages = gtk::Entry::new();
        pages.set_placeholder_text(Some(wordcraft_gnome::t!("Pages")));
        accessible_name(&pages, wordcraft_gnome::t!("Pages"));
        pages.set_width_chars(8);
        pages.set_max_width_chars(8);
        pages.set_valign(gtk::Align::Center);
        pages.set_visible(at.is_some());
        if let Some(item) = at.and_then(|at| self.chosen.borrow().get(at).cloned()) {
            pages.set_text(&item.pages);
        }
        let (weak, tag) = (Rc::downgrade(self), entry.tag.clone());
        pages.connect_changed(move |pages| {
            let Some(sources) = weak.upgrade() else {
                return;
            };
            if let Some(item) = sources
                .chosen
                .borrow_mut()
                .iter_mut()
                .find(|item| item.tag == tag)
            {
                item.pages = pages.text().trim().to_string();
            }
            sources.refresh();
        });
        let weak = Rc::downgrade(self);
        pages.connect_activate(move |_| {
            if let Some(sources) = weak.upgrade() {
                sources.cite();
            }
        });
        let (weak, tag) = (Rc::downgrade(self), entry.tag.clone());
        let entry_pages = pages.clone();
        check.connect_toggled(move |check| {
            let Some(sources) = weak.upgrade() else {
                return;
            };
            {
                let mut chosen = sources.chosen.borrow_mut();
                chosen.retain(|item| item.tag != tag);
                if check.is_active() {
                    chosen.push(CiteRef {
                        tag: tag.clone(),
                        pages: entry_pages.text().trim().to_string(),
                        no_author: sources.hide_author.is_active(),
                        ..Default::default()
                    });
                }
            }
            entry_pages.set_visible(check.is_active());
            sources.arrange();
            sources.refresh();
        });
        row.add_suffix(&pages);
        let change = gtk::Button::from_icon_name("document-edit-symbolic");
        change.add_css_class("flat");
        change.set_valign(gtk::Align::Center);
        change.set_tooltip_text(Some(wordcraft_gnome::t!("Edit Source")));
        accessible_name(&change, wordcraft_gnome::t!("Edit Source"));
        change.connect_clicked(move |_| edit());
        row.add_suffix(&change);
        row
    }

    /// The form of a source: the one with `tag`, or a new one.
    fn form(self: &Rc<Self>, tag: Option<&str>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let existing = tag.and_then(|tag| {
            let current = ui.current.borrow();
            citations::source(&current.as_ref()?.session, tag)
        });
        let new = existing.is_none();
        let title = if new {
            wordcraft_gnome::t!("New Source")
        } else {
            wordcraft_gnome::t!("Edit Source")
        };
        let mut source = existing.unwrap_or_else(|| Source {
            kind: "book".into(),
            ..Default::default()
        });
        // The form has one row for the author, whoever it is.
        let organization = Rc::new(Cell::new(!source.corporate.is_empty()));
        if organization.get() {
            source.author = std::mem::take(&mut source.corporate);
        }
        let source = Rc::new(RefCell::new(source));
        let view = ToolbarView::new();
        let header = HeaderBar::new();
        header.set_show_end_title_buttons(false);
        let save = gtk::Button::with_label(if new {
            wordcraft_gnome::t!("Add")
        } else {
            wordcraft_gnome::t!("Apply")
        });
        save.add_css_class("suggested-action");
        save.set_widget_name("source-save");
        header.pack_end(&save);
        view.add_top_bar(&header);
        let page = adw::PreferencesPage::new();
        let kinds = citations::kinds();
        let group = adw::PreferencesGroup::new();
        let kind = adw::ComboRow::new();
        kind.set_title(wordcraft_gnome::t!("Type"));
        kind.set_widget_name("source-kind");
        let labels: Vec<&str> = kinds.iter().map(|kind| kind.label).collect();
        kind.set_model(Some(&gtk::StringList::new(&labels)));
        kind.set_selected(citations::kind_of(&source.borrow()) as u32);
        group.add(&kind);
        page.add(&group);
        let fields = Rc::new(RefCell::new(Vec::<adw::PreferencesGroup>::new()));
        let show: Rc<dyn Fn(usize)> = {
            let (source, page, save) = (source.clone(), page.downgrade(), save.downgrade());
            let organization = organization.clone();
            Rc::new(move |index| {
                let (Some(page), Some(save)) = (page.upgrade(), save.upgrade()) else {
                    return;
                };
                for group in fields.borrow_mut().drain(..) {
                    page.remove(&group);
                }
                let kinds = citations::kinds();
                let Some(kind) = kinds.get(index) else {
                    return;
                };
                let group = adw::PreferencesGroup::new();
                for field in kind.main {
                    group.add(&field_row(&source, kind.id, field, &save));
                    if *field == "author" {
                        group.add(&organization_row(&organization));
                    }
                }
                page.add(&group);
                fields.borrow_mut().push(group);
                if !kind.more.is_empty() {
                    let group = adw::PreferencesGroup::new();
                    let more = adw::ExpanderRow::new();
                    more.set_title(wordcraft_gnome::t!("More Details"));
                    more.set_expanded(
                        kind.more
                            .iter()
                            .any(|field| !citations::field(&source.borrow(), field).is_empty()),
                    );
                    for field in kind.more {
                        more.add_row(&field_row(&source, kind.id, field, &save));
                    }
                    group.add(&more);
                    page.add(&group);
                    fields.borrow_mut().push(group);
                }
                savable(&source.borrow(), &save);
            })
        };
        show(kind.selected() as usize);
        let changed = source.clone();
        kind.connect_selected_notify(move |kind| {
            let index = kind.selected() as usize;
            if let Some(kind) = citations::kinds().get(index) {
                citations::set_kind(&mut changed.borrow_mut(), kind.id);
            }
            show(index);
        });
        view.set_content(Some(&page));
        let pushed = adw::NavigationPage::new(&view, title);
        let weak = Rc::downgrade(self);
        save.connect_clicked(move |_| {
            let Some(sources) = weak.upgrade() else {
                return;
            };
            let Some(ui) = sources.ui.upgrade() else {
                return;
            };
            let mut source = source.borrow().clone();
            if organization.get() {
                source.corporate = std::mem::take(&mut source.author);
            }
            let mut tag = String::new();
            let done = tools_change(&ui, |s| {
                tag = citations::save_source(s, &source)?;
                Ok(())
            });
            if !done {
                return;
            }
            // A new source is the one about to be cited.
            if new && sources.purpose != Purpose::Manage {
                sources.chosen.borrow_mut().push(CiteRef {
                    tag,
                    no_author: sources.hide_author.is_active(),
                    ..Default::default()
                });
            }
            sources.arrange();
            sources.search.set_text("");
            sources.fill();
            sources.pages.pop();
        });
        self.pages.push(&pushed);
    }
}

/// A source needs something to be known by.
fn savable(source: &Source, save: &gtk::Button) {
    save.set_sensitive(
        ["title", "author"]
            .iter()
            .any(|field| !citations::field(source, field).trim().is_empty()),
    );
}

fn field_row(
    source: &Rc<RefCell<Source>>,
    kind: &str,
    field: &'static str,
    save: &gtk::Button,
) -> adw::EntryRow {
    let row = adw::EntryRow::new();
    row.set_widget_name(&format!("source-{field}"));
    row.set_use_markup(false);
    row.set_title(citations::field_label(kind, field));
    row.set_text(&citations::field(&source.borrow(), field));
    let (source, weak) = (source.clone(), save.downgrade());
    row.connect_changed(move |row| {
        citations::set_field(&mut source.borrow_mut(), field, &row.text());
        if let Some(save) = weak.upgrade() {
            savable(&source.borrow(), &save);
        }
    });
    let weak = save.downgrade();
    row.connect_entry_activated(move |_| {
        if let Some(save) = weak.upgrade().filter(|save| save.is_sensitive()) {
            save.emit_clicked();
        }
    });
    row
}

/// Whether the author is an organization, whose name isn't split into first and last.
fn organization_row(organization: &Rc<Cell<bool>>) -> adw::SwitchRow {
    let row = adw::SwitchRow::new();
    row.set_title(wordcraft_gnome::t!("The Author Is an Organization"));
    row.set_subtitle(wordcraft_gnome::t!(
        "People are written like this: García, Ana; López, Luis"
    ));
    row.set_active(organization.get());
    let organization = organization.clone();
    row.connect_active_notify(move |row| organization.set(row.is_active()));
    row
}
