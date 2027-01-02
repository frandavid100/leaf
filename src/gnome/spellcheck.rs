use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use wordcraft_gnome::proofing::{self, Issue as ProofIssue};

pub(super) fn refresh_all_proofing(ui: &Rc<Ui>) {
    let mut docs = WORKSPACES.with(|hosts| {
        hosts
            .borrow()
            .iter()
            .flat_map(|h| {
                h.docs
                    .borrow()
                    .iter()
                    .map(|(_, u)| u.clone())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    });
    if docs.is_empty() {
        docs.push(ui.clone());
    }
    for u in docs {
        if u.closed.get() {
            continue;
        }
        if let Some(d) = u.current.borrow_mut().as_mut() {
            d.session.relayout();
        }
        refresh_document_appearance(&u);
        if let Some(panel) = u.spelling.borrow().as_ref() {
            panel.invalidate();
        }
    }
}

pub(super) fn set_live_proofing(on: bool) -> Result<(), String> {
    // Preferences initialize the next blank document; existing documents own theirs.
    wordcraft_gnome::preferences::set_check_spelling(on)
}

pub(super) fn proof_replace(ui: &Rc<Ui>, issue: &ProofIssue, text: &str) {
    let result = {
        let mut v = ui.current.borrow_mut();
        let Some(d) = v.as_mut() else { return };
        proofing::replace(&mut d.session, issue, text)
    };
    match result {
        Ok(true) => after_content_change(ui),
        Ok(false) => {}
        Err(e) => ui.toasts.add_toast(toast(&e)),
    }
}

/// A tab's derived issue list, with one worker at a time and a coalesced rescan.
/// Navigation is explicit: publishing scan results never moves the document cursor.
pub(super) struct SpellReview {
    pub(super) ui: std::rc::Weak<Ui>,
    pub(super) toggle: gtk::ToggleButton,
    pub(super) list: gtk::ListBox,
    pub(super) status: gtk::Label,
    /// What `status` says, or will when the Review panel opens.
    status_text: Cell<&'static str>,
    pub(super) index: Cell<Option<usize>>,
    pub(super) issues: RefCell<Vec<ProofIssue>>,
    choices: RefCell<Vec<Vec<String>>>,
    ignored: RefCell<Vec<ProofIssue>>,
    ignored_document: Cell<Option<(u64, u64)>>,
    pub(super) identity: Cell<Option<(u64, u64)>>,
    // Retained actions may have a current lease while the complete scan is dirty.
    pub(super) checked: Cell<Option<(u64, u64)>>,
    pub(super) source: RefCell<Option<glib::SourceId>>,
    pub(super) debounce: RefCell<Option<glib::SourceId>>,
    pub(super) generation: Cell<u64>,
    pub(super) queued: Cell<bool>,
    worker_cancel: RefCell<Option<Arc<AtomicBool>>>,
    snapshot: RefCell<Option<wordcraft_doc::Document>>,
    // What the listed findings were found with, besides the document.
    rules: Cell<Option<proofing::Rules>>,
    corrections: Arc<std::sync::Mutex<proofing::Corrections>>,
    cards: RefCell<Vec<(ProofIssue, Vec<String>, gtk::Widget)>>,
}
impl SpellReview {
    /// Say how the check goes, at once if the panel is open. While it is closed nobody sees it,
    /// and for a label that changes GTK measures the whole window again, twice for each letter.
    fn show_status(&self, text: &'static str) {
        self.status_text.set(text);
        if !self.is_closed() {
            self.status.set_visible(self.issues.borrow().is_empty());
            self.status.set_text(text);
        }
    }
    fn is_closed(&self) -> bool {
        self.ui.upgrade().is_some_and(|ui| {
            ui.review
                .borrow()
                .as_ref()
                .is_some_and(|review| !review.is_open())
        })
    }
    pub(super) fn stop(&self) {
        if let Some(cancel) = self.worker_cancel.borrow_mut().take() {
            cancel.store(true, Ordering::Release);
        }
        if let Some(id) = self.source.borrow_mut().take() {
            id.remove();
        }
        if let Some(id) = self.debounce.borrow_mut().take() {
            id.remove();
        }
        self.queued.set(false);
    }
    pub(super) fn invalidate(self: &Rc<Self>) {
        self.checked.set(None);
        self.generation.set(self.generation.get().wrapping_add(1));
        self.index.set(None);
        // Keep only findings that can be remapped unambiguously and are still
        // reported by the current paragraph. Retained callbacks use this lease.
        if let Some(ui) = self.ui.upgrade() {
            let mut c = ui.current.borrow_mut();
            if let Some(d) = c.as_mut() {
                let same_doc = self.identity.get().map(|id| id.0) == Some(d.session.document_id());
                if !same_doc {
                    self.cards.borrow_mut().clear();
                }
                let old = self.snapshot.borrow();
                let mut retained = Vec::new();
                let mut choices = Vec::new();
                let mut paragraphs: Vec<(Pos, Vec<ProofIssue>)> = Vec::new();
                let rules = Some(proofing::Rules::of(&d.session));
                let same_rules = self.rules.replace(rules) == rules
                    && old
                        .as_ref()
                        .is_some_and(|old| Arc::ptr_eq(&old.styles, &d.session.doc.styles));
                if let Some(old) = old.as_ref().filter(|_| same_doc) {
                    // Moved, not copied: there can be thousands, and every key passes here.
                    let mut old_choices = self.choices.take().into_iter();
                    for issue in self.issues.take() {
                        let choice = old_choices.next().unwrap_or_default();
                        let paragraph = old.para_at(&issue.start);
                        let now = d.session.doc.para_at(&issue.start);
                        // An untouched paragraph is shared by both documents.
                        let changed = paragraph.map(std::ptr::from_ref)
                            != now.map(std::ptr::from_ref)
                            && paragraph != now;
                        // The same paragraph under the same rules has the same findings.
                        // Checking each one again on every key slows typing down.
                        if !changed && same_rules && paragraph.is_some() {
                            choices.push(choice);
                            retained.push(issue);
                            continue;
                        }
                        let Some(next) = proofing::remap_issue(old, &d.session.doc, &issue) else {
                            continue;
                        };
                        let key = Pos {
                            off: 0,
                            ..next.start.clone()
                        };
                        if !paragraphs.iter().any(|(p, _)| p == &key) {
                            paragraphs
                                .push((key.clone(), proofing::paragraph_issues(&d.session, &key)));
                        }
                        if paragraphs
                            .iter()
                            .find(|(p, _)| p == &key)
                            .unwrap()
                            .1
                            .contains(&next)
                        {
                            // Typing elsewhere in the paragraph leaves the word and its
                            // language, and so its suggestions, as they were.
                            let typed = same_rules
                                && paragraph.map(|p| &p.text)
                                    != d.session.doc.para_at(&next.start).map(|p| &p.text);
                            choices.push(if changed && !typed {
                                proofing::suggestions(&mut d.session, &next)
                            } else {
                                choice
                            });
                            retained.push(next);
                        }
                    }
                }
                let ignored = old
                    .as_ref()
                    .filter(|_| same_doc)
                    .map(|old| {
                        self.ignored
                            .borrow()
                            .iter()
                            .filter_map(|i| proofing::remap_issue(old, &d.session.doc, i))
                            .collect()
                    })
                    .unwrap_or_default();
                drop(old);
                self.ignored.replace(ignored);
                self.issues.replace(retained);
                self.choices.replace(choices);
                self.snapshot.replace(Some(d.session.doc.clone()));
                self.identity
                    .set(Some((d.session.document_id(), d.session.rev())));
            }
        }
        self.show_status(wordcraft_gnome::t!("Checking…"));
        if let Some(ui) = self.ui.upgrade() {
            if let Some(review) = ui.review.borrow().as_ref() {
                review.schedule();
            }
        }
        if let Some(id) = self.debounce.borrow_mut().take() {
            id.remove();
        }
        self.queued.set(false);
        // Findings belong to the document, independently of the visible panel.
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
            if let Some(s) = weak.upgrade() {
                s.debounce.borrow_mut().take();
                s.scan();
            }
        });
        self.debounce.replace(Some(id));
    }
    pub(super) fn scan(self: &Rc<Self>) {
        let Some(ui) = self.ui.upgrade().filter(|u| !u.closed.get()) else {
            return;
        };
        if let Some(id) = self.debounce.borrow_mut().take() {
            id.remove();
        }
        if self.source.borrow().is_some() {
            self.queued.set(true);
            return;
        }
        self.queued.set(false);
        let Some((doc, prefs, rules)) = ui.current.borrow().as_ref().map(|d| {
            (
                d.session.doc.clone(),
                d.session.prefs.clone(),
                proofing::Rules::of(&d.session),
            )
        }) else {
            return;
        };
        let identity = document_identity(&ui);
        let document = identity;
        if self.ignored_document.replace(document).map(|id| id.0) != document.map(|id| id.0) {
            self.ignored.borrow_mut().clear();
        }
        let generation = self.generation.get();
        self.show_status(wordcraft_gnome::t!("Checking…"));
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.worker_cancel.replace(Some(cancel.clone()));
        let known = self.corrections.clone();
        std::thread::spawn(move || {
            if cancel.load(Ordering::Acquire) {
                return;
            }
            let mut session = Session::new(doc);
            session.prefs = prefs;
            // Closing a tab also releases its worker's immutable snapshot;
            // there is no reason to compute hundreds of obsolete choices.
            let cancelled = || cancel.load(Ordering::Acquire);
            let mut known = known.lock().unwrap_or_else(|e| e.into_inner());
            let entries = proofing::issues_with_corrections(&session, &mut known, cancelled);
            if let Some(entries) = entries.filter(|_| !cancelled()) {
                let _ = tx.send(entries);
            }
        });
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local(std::time::Duration::from_millis(25), move || {
            let Some(s) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let Some(ui) = s.ui.upgrade().filter(|u| !u.closed.get()) else {
                s.source.borrow_mut().take();
                return glib::ControlFlow::Break;
            };
            match rx.try_recv() {
                Ok(issues) => {
                    s.source.borrow_mut().take();
                    s.worker_cancel.borrow_mut().take();
                    if document_identity(&ui) == identity && s.generation.get() == generation {
                        s.identity.set(identity);
                        s.checked.set(identity);
                        s.rules.set(Some(rules));
                        s.snapshot
                            .replace(ui.current.borrow().as_ref().map(|d| d.session.doc.clone()));
                        let (issues, choices): (Vec<_>, Vec<_>) = issues
                            .into_iter()
                            .filter(|(i, _)| !s.ignored.borrow().contains(i))
                            .unzip();
                        s.issues.replace(issues);
                        s.choices.replace(choices);
                        s.render_list();
                    }
                    if s.queued.replace(false) {
                        s.scan();
                    }
                    glib::ControlFlow::Break
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(_) => {
                    s.source.borrow_mut().take();
                    s.worker_cancel.borrow_mut().take();
                    if document_identity(&ui) != identity || s.generation.get() != generation {
                        if s.queued.replace(false) {
                            s.scan();
                        }
                        return glib::ControlFlow::Break;
                    }
                    s.show_status(wordcraft_gnome::t!("The spelling check could not finish."));
                    s.identity.set(identity);
                    s.checked.set(identity);
                    if let Some(review) = ui.review.borrow().as_ref() {
                        review.refresh_soon();
                    }
                    glib::ControlFlow::Break
                }
            }
        });
        self.source.replace(Some(id));
        if let Some(review) = ui.review.borrow().as_ref() {
            review.refresh_soon();
        }
    }
    pub(super) fn render_list(self: &Rc<Self>) {
        self.show_status(self.status_text.get());
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        if self.identity.get().is_none() {
            return;
        }
        self.show_status(wordcraft_gnome::t!(
            "No corrections found in text with available proofing tools."
        ));
        self.status.set_tooltip_text(Some(wordcraft_gnome::t!(
            "Languages without installed dictionaries are skipped."
        )));
        let issues = self.issues.borrow();
        let old_cards = self.cards.take();
        // A document can have thousands of findings, and their cards are only seen in the
        // Review panel, which asks for them again when it opens.
        if self.is_closed() {
            return;
        }
        let mut cards = Vec::new();
        for (n, issue) in issues.iter().enumerate() {
            let options = self.choices.borrow().get(n).cloned().unwrap_or_default();
            if let Some((_, _, card)) = old_cards
                .iter()
                .find(|(i, c, _)| i == issue && c == &options)
            {
                for prefix in [
                    "proofing-go-",
                    "proofing-apply-",
                    "proofing-ignore-",
                    "proofing-menu-",
                ] {
                    rename_finding_control(card, prefix, n);
                }
                cards.push((issue.clone(), options, card.clone()));
                continue;
            }
            let row = gtk::ListBoxRow::new();
            row.set_widget_name(&format!("proofing-issue-{n}"));
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            line.add_css_class("comment-thread");
            line.set_overflow(gtk::Overflow::Hidden);
            let body = gtk::Box::new(gtk::Orientation::Vertical, 5);
            body.set_hexpand(true);
            body.set_margin_start(6);
            body.set_margin_end(6);
            body.set_margin_top(8);
            body.set_margin_bottom(8);
            let go = gtk::Button::new();
            go.add_css_class("flat");
            go.set_widget_name(&format!("proofing-go-{n}"));
            let heading = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            heading.append(&review_type_icon(ReviewKind::Correction));
            let text = gtk::Label::new(Some(&issue.text));
            text.set_xalign(0.);
            text.set_wrap(true);
            text.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            text.set_max_width_chars(1);
            text.set_hexpand(true);
            text.add_css_class("heading");
            heading.append(&text);
            go.set_child(Some(&heading));
            accessible_name(
                &go,
                if issue.spelling {
                    wordcraft_gnome::t!("Spelling Correction")
                } else {
                    wordcraft_gnome::t!("Grammar Correction")
                },
            );
            let weak = Rc::downgrade(self);
            let target = issue.clone();
            let identity = self.identity.get();
            go.connect_clicked(move |_| {
                if let Some(s) = weak.upgrade() {
                    s.select_issue(&target, identity);
                }
            });
            body.append(&go);
            let message = gtk::Label::new(Some(&wordcraft_gnome::proofing::description(issue)));
            message.set_xalign(0.);
            message.set_wrap(true);
            message.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            message.set_max_width_chars(1);
            body.append(&message);
            let proposal = self
                .choices
                .borrow()
                .get(n)
                .and_then(|c| c.first())
                .cloned();
            if let Some(proposal) = proposal.as_ref() {
                let shown = if proposal.is_empty() {
                    wordcraft_gnome::t!("Remove").to_owned()
                } else {
                    proposal.clone()
                };
                let label = gtk::Label::new(Some(&wordcraft_gnome::i18n::interpolate(
                    wordcraft_gnome::t!("Suggestion: {text}"),
                    &[("text", shown)],
                )));
                label.set_xalign(0.);
                label.set_wrap(true);
                label.set_max_width_chars(1);
                label.add_css_class("dim-label");
                body.append(&label);
            }
            let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let apply = gtk::Button::with_label(wordcraft_gnome::t!("Apply"));
            apply.set_widget_name(&format!("proofing-apply-{n}"));
            apply.set_hexpand(true);
            apply.set_sensitive(proposal.is_some());
            let weak = Rc::downgrade(self);
            let target = issue.clone();
            let identity = self.identity.get();
            apply.connect_clicked(move |_| {
                let Some(s) = weak
                    .upgrade()
                    .filter(|s| s.current_issue(&target, identity))
                else {
                    return;
                };
                let Some(ui) = s.ui.upgrade() else { return };
                if let Some(text) = proposal.as_deref() {
                    proof_replace(&ui, &target, text);
                }
            });
            actions.append(&apply);
            let ignore = gtk::Button::with_label(wordcraft_gnome::t!("Ignore"));
            ignore.set_widget_name(&format!("proofing-ignore-{n}"));
            ignore.set_hexpand(true);
            accessible_name(&ignore, wordcraft_gnome::t!("Ignore This Occurrence"));
            let weak = Rc::downgrade(self);
            let target = issue.clone();
            let identity = self.identity.get();
            ignore.connect_clicked(move |_| {
                let Some(s) = weak
                    .upgrade()
                    .filter(|s| s.current_issue(&target, identity))
                else {
                    return;
                };
                s.ignored.borrow_mut().push(target.clone());
                let index = s.issues.borrow().iter().position(|i| i == &target);
                if let Some(n) = index {
                    s.issues.borrow_mut().remove(n);
                    let choice_len = s.choices.borrow().len();
                    if n < choice_len {
                        s.choices.borrow_mut().remove(n);
                    }
                    s.index.set(None);
                    s.render_list();
                }
            });
            actions.append(&ignore);
            body.append(&actions);
            line.append(&body);
            let menu = gtk::MenuButton::new();
            menu.set_icon_name("view-more-symbolic");
            menu.add_css_class("flat");
            menu.set_valign(gtk::Align::Start);
            menu.set_margin_top(6);
            menu.set_widget_name(&format!("proofing-menu-{n}"));
            accessible_name(&menu, wordcraft_gnome::t!("Correction Options"));
            let weak = Rc::downgrade(self);
            let menu_issue = issue.clone();
            let identity = self.identity.get();
            menu.set_create_popup_func(move |button| {
                let Some(s) = weak
                    .upgrade()
                    .filter(|s| s.current_issue(&menu_issue, identity))
                else {
                    return;
                };
                let Some(ui) = s.ui.upgrade() else { return };
                let root = gio::Menu::new();
                let group = gio::SimpleActionGroup::new();
                let pop = gtk::PopoverMenu::from_model(Some(&root));
                pop.insert_action_group("context", Some(&group));
                append_proofing_actions(&root, &group, &pop, &ui, menu_issue.clone());
                button.set_popover(Some(&pop));
            });
            line.append(&menu);
            cards.push((issue.clone(), options, line.clone().upcast()));
            row.set_child(Some(&line));
            self.list.append(&row);
        }
        self.cards.replace(cards);
        if let Some(ui) = self.ui.upgrade() {
            if let Some(review) = ui.review.borrow().as_ref() {
                review.refresh_soon();
            }
        }
    }
    pub(super) fn review_cards(&self) -> Vec<(Pos, gtk::Widget)> {
        self.cards
            .borrow()
            .iter()
            .map(|(i, _, w)| (i.start.clone(), w.clone()))
            .collect()
    }
    fn current_issue(&self, issue: &ProofIssue, identity: Option<(u64, u64)>) -> bool {
        self.identity.get().map(|id| id.0) == identity.map(|id| id.0)
            && self
                .ui
                .upgrade()
                .is_some_and(|ui| !ui.closed.get() && document_identity(&ui) == self.identity.get())
            && self.issues.borrow().contains(issue)
    }
    fn select_issue(self: &Rc<Self>, issue: &ProofIssue, identity: Option<(u64, u64)>) {
        if !self.current_issue(issue, identity) {
            return;
        }
        let index = self.issues.borrow().iter().position(|i| i == issue);
        if let Some(n) = index {
            self.select(n);
        }
    }
    pub(super) fn item(&self) -> Option<ProofIssue> {
        self.issues.borrow().get(self.index.get()?).cloned()
    }
    pub(super) fn select(self: &Rc<Self>, index: usize) {
        let Some(ui) = self.ui.upgrade().filter(|u| !u.closed.get()) else {
            return;
        };
        if document_identity(&ui) != self.identity.get() {
            self.invalidate();
            return;
        }
        if let Some(review) = ui.review.borrow().as_ref() {
            review.show(Some(ReviewKind::Correction));
        }
        self.index.set(Some(index));
        let Some(issue) = self.item() else { return };
        {
            let mut v = ui.current.borrow_mut();
            let Some(d) = v.as_mut() else { return };
            if let Err(e) = proofing::select(&mut d.session, &issue) {
                ui.toasts.add_toast(toast(&e));
                return;
            }
        }
        refresh_selection(&ui);
        caret_ensure_visible(&ui);
        ui.document_box.grab_focus();
    }
    pub(super) fn show(self: &Rc<Self>) {
        let Some(ui) = self.ui.upgrade().filter(|u| !u.closed.get()) else {
            return;
        };
        if let Some(search) = ui.search.borrow().as_ref() {
            search.toggle.set_active(false);
        }
        if let Some(review) = ui.review.borrow().as_ref() {
            review.show(Some(ReviewKind::Correction));
            return;
        }
        let already_active = self.toggle.is_active();
        self.toggle.set_active(true);
        ui.sidebar_pages.set_visible_child_name("navigation");
        ui.navigation_pages.set_visible_child_name("proofing");
        ui.sidebar_button.set_active(true);
        if already_active {
            self.scan();
        }
    }
}

pub(super) fn show_spelling(ui: &Rc<Ui>, _parent: &ApplicationWindow) {
    if let Some(panel) = ui.spelling.borrow().as_ref() {
        panel.show();
    }
}

pub(super) fn install_spelling(ui: &Rc<Ui>, toggle: &gtk::ToggleButton) -> Rc<SpellReview> {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    body.set_widget_name("proofing-panel");
    accessible_name(&body, wordcraft_gnome::t!("Spelling and Grammar"));
    let status = gtk::Label::new(None);
    status.set_widget_name("proofing-status");
    status.set_visible(false);
    status.set_wrap(true);
    status.set_xalign(0.0);
    status.set_max_width_chars(1);
    status.set_margin_start(10);
    status.set_margin_end(10);
    status.add_css_class("dim-label");
    body.append(&status);
    let list = gtk::ListBox::new();
    list.set_widget_name("proofing-issues");
    list.set_activate_on_single_click(true);
    list.add_css_class("navigation-sidebar");
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_widget_name("proofing-scroll");
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.set_min_content_height(70);
    scroll.set_child(Some(&list));
    body.append(&scroll);
    ui.navigation_pages.add_named(&body, Some("proofing"));
    let s = Rc::new(SpellReview {
        ui: Rc::downgrade(ui),
        toggle: toggle.clone(),
        list,
        status,
        status_text: Cell::new(""),
        index: Cell::new(None),
        issues: RefCell::new(Vec::new()),
        choices: RefCell::new(Vec::new()),
        ignored: RefCell::new(Vec::new()),
        ignored_document: Cell::new(None),
        identity: Cell::new(None),
        checked: Cell::new(None),
        source: RefCell::new(None),
        debounce: RefCell::new(None),
        generation: Cell::new(0),
        queued: Cell::new(false),
        worker_cancel: RefCell::new(None),
        snapshot: RefCell::new(None),
        rules: Cell::new(None),
        corrections: Default::default(),
        cards: RefCell::new(Vec::new()),
    });
    let weak = Rc::downgrade(&s);
    s.list.connect_row_activated(move |_, row| {
        if let Some(s) = weak.upgrade() {
            s.select(row.index() as usize);
        }
    });
    s
}

pub(super) const TEXT_LANGUAGES: &[(&str, &str)] = &[
    ("en-US", "English (United States)"),
    ("en-GB", "English (United Kingdom)"),
    ("es-ES", "Español (España)"),
    ("es-MX", "Español (México)"),
    ("es-AR", "Español (Argentina)"),
    ("fr-FR", "Français"),
    ("de-DE", "Deutsch"),
    ("it-IT", "Italiano"),
    ("pt-BR", "Português (Brasil)"),
    ("pl-PL", "Polski"),
    ("ru-RU", "Русский"),
    ("ca-ES", "Català"),
    ("eu-ES", "Euskara"),
    ("gl-ES", "Galego"),
];
pub(super) fn show_text_language(ui: &Rc<Ui>, _parent: &ApplicationWindow) {
    format_bar::open_group(ui, "text", Some("language"));
    if let Some(tools) = ui.text_tools.borrow().as_ref() {
        tools.page("language");
    }
}

fn rename_finding_control(root: &gtk::Widget, prefix: &str, index: usize) {
    if root.widget_name().starts_with(prefix) {
        root.set_widget_name(&format!("{prefix}{index}"));
    }
    let mut child = root.first_child();
    while let Some(w) = child {
        child = w.next_sibling();
        rename_finding_control(&w, prefix, index);
    }
}
