use super::*;
use wordcraft_gnome::review as revisions;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ReviewKind {
    Correction,
    Change,
    Comment,
}
pub(super) fn review_type_icon(kind: ReviewKind) -> gtk::Image {
    let (name, label) = match kind {
        ReviewKind::Correction => (
            "tools-check-spelling-symbolic",
            wordcraft_gnome::t!("Correction"),
        ),
        ReviewKind::Change => (
            "document-edit-symbolic",
            wordcraft_gnome::t!("Tracked Change"),
        ),
        ReviewKind::Comment => ("comment-symbolic", wordcraft_gnome::t!("Comment")),
    };
    let icon = gtk::Image::from_icon_name(name);
    icon.set_pixel_size(16);
    icon.set_valign(gtk::Align::Start);
    icon.set_tooltip_text(Some(label));
    accessible_name(&icon, label);
    icon
}
pub(super) struct ReviewPanel {
    ui: std::rc::Weak<Ui>,
    toggle: gtk::ToggleButton,
    pub(super) filter: gtk::DropDown,
    pub(super) content: gtk::Box,
    status: gtk::Label,
    marks: gtk::CheckButton,
    all: gtk::Box,
    scroll: gtk::ScrolledWindow,
    pub(super) rebuilding: Cell<bool>,
    pending: Debounce,
    idle_pending: Cell<bool>,
    document: Cell<Option<u64>>,
    changes: RefCell<Vec<(revisions::Change, gtk::Widget)>>,
    pub(super) accessibility: accessibility_review::Shown,
}
/// The place of the accessibility check in the filter. "All" leaves it out: it is for when
/// someone wants to know, not one more thing to answer.
const ACCESSIBILITY: u32 = 4;
impl ReviewPanel {
    fn includes(&self, kind: ReviewKind) -> bool {
        self.filter.selected() == 0
            || self.filter.selected()
                == match kind {
                    ReviewKind::Correction => 1,
                    ReviewKind::Change => 2,
                    ReviewKind::Comment => 3,
                }
    }
    pub(super) fn show(self: &Rc<Self>, kind: Option<ReviewKind>) {
        let Some(ui) = self.ui.upgrade().filter(|u| !u.closed.get()) else {
            return;
        };
        if let Some(kind) = kind.filter(|k| !self.includes(*k)) {
            self.filter.set_selected(match kind {
                ReviewKind::Correction => 1,
                ReviewKind::Change => 2,
                ReviewKind::Comment => 3,
            });
        }
        if !self.toggle.is_active() {
            self.toggle.set_active(true);
            return;
        }
        if let Some(search) = ui.search.borrow().as_ref() {
            search.toggle.set_active(false);
        }
        ui.sidebar_pages.set_visible_child_name("navigation");
        ui.navigation_pages.set_visible_child_name("review");
        ui.sidebar_button.set_active(true);
        if let Some(spell) = ui.spelling.borrow().as_ref() {
            if spell.checked.get() != document_identity(&ui)
                && spell.source.borrow().is_none()
                && spell.debounce.borrow().is_none()
            {
                spell.scan();
            }
        }
        self.refresh();
    }
    /// Whether the panel is open.
    pub(super) fn is_open(&self) -> bool {
        self.toggle.is_active()
    }
    pub(super) fn schedule(self: &Rc<Self>) {
        if self.rebuilding.get() || !self.toggle.is_active() {
            return;
        }
        // Wait for a pause in typing: rebuilding the cards on every keystroke
        // cost more than the time between keystrokes in long documents.
        self.pending.schedule(
            self,
            std::time::Duration::from_millis(300),
            |s| &s.pending,
            |s| s.refresh(),
        );
    }
    /// Rebuilds on the next idle cycle. Used when findings arrive or the user
    /// acts on the panel, so cards never lag behind the findings they show.
    pub(super) fn refresh_soon(self: &Rc<Self>) {
        if self.rebuilding.get() || !self.toggle.is_active() || self.idle_pending.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(s) = weak.upgrade() {
                s.idle_pending.set(false);
                s.refresh();
            }
        });
    }
    pub(super) fn refresh(self: &Rc<Self>) {
        let Some(ui) = self.ui.upgrade().filter(|u| !u.closed.get()) else {
            return;
        };
        if !self.toggle.is_active() || self.rebuilding.replace(true) {
            return;
        }
        let id = ui
            .current
            .borrow()
            .as_ref()
            .map(|d| d.session.document_id());
        let old_y = if self.document.replace(id) == id {
            self.scroll.vadjustment().value()
        } else {
            self.changes.borrow_mut().clear();
            self.accessibility.forget();
            0.
        };
        let Some(annotations) = ui.annotations.borrow().as_ref().cloned() else {
            self.rebuilding.set(false);
            return;
        };
        if self.includes(ReviewKind::Comment) {
            annotations.refresh();
        }
        let (comments, changes) = {
            let mut c = ui.current.borrow_mut();
            if let Some(d) = c.as_mut() {
                let changes = revisions::changes(&mut d.session).unwrap_or_default();
                // With no changes left there is nothing to hide, and the next one must show.
                if changes.is_empty() && !revisions::marked(&d.session) {
                    let _ = revisions::set_marked(&mut d.session, true);
                }
                self.marks.set_active(revisions::marked(&d.session));
                (wordcraft_gnome::annotations::comments(&d.session), changes)
            } else {
                (Vec::new(), Vec::new())
            }
        };
        let mut rows: Vec<(Pos, ReviewKind, gtk::Widget)> = Vec::new();
        let mut child = self.content.first_child();
        while let Some(w) = child {
            child = w.next_sibling();
            let name = w.widget_name();
            let comment = name
                .strip_prefix("comment-thread-")
                .and_then(|id| id.parse::<u32>().ok())
                .and_then(|id| comments.iter().find(|c| c.id == id));
            let is_draft = name == "comment-composer";
            if self.includes(ReviewKind::Comment) && (comment.is_some() || is_draft) {
                let pos = comment
                    .and_then(|c| c.anchor.clone())
                    .or_else(|| {
                        ui.current
                            .borrow()
                            .as_ref()
                            .map(|d| d.session.sel.focus.clone())
                    })
                    .unwrap_or_else(|| Pos::body(0, 0));
                rows.push((pos, ReviewKind::Comment, w));
            } else if !name.starts_with("review-correction-")
                && !name.starts_with("review-change-")
                && !(name.starts_with("accessibility-") && self.filter.selected() == ACCESSIBILITY)
            {
                self.content.remove(&w);
            }
        }
        if self.includes(ReviewKind::Correction) {
            if let Some(spell) = ui.spelling.borrow().as_ref() {
                spell.render_list();
                for (n, (pos, card)) in spell.review_cards().into_iter().enumerate() {
                    if let Some(row) = card
                        .parent()
                        .and_then(|p| p.downcast::<gtk::ListBoxRow>().ok())
                    {
                        row.set_child(None::<&gtk::Widget>);
                    }
                    card.set_widget_name(&format!("review-correction-{n}"));
                    rows.push((pos, ReviewKind::Correction, card));
                }
            }
        }
        if self.includes(ReviewKind::Change) {
            let identity = document_identity(&ui);
            let previous = self.changes.take();
            let mut cache = Vec::new();
            for (n, change) in changes.into_iter().enumerate() {
                let card = previous
                    .iter()
                    .find(|(c, _)| c == &change)
                    .map(|(_, w)| w.clone())
                    .unwrap_or_else(|| revision_card(&ui, &change, n, identity).upcast());
                rows.push((change.start.clone(), ReviewKind::Change, card.clone()));
                cache.push((change, card));
            }
            self.changes.replace(cache);
        } else {
            self.changes.borrow_mut().clear();
        }

        let listed = !self.changes.borrow().is_empty();
        self.marks.set_visible(listed);
        self.all.set_visible(listed);

        let mut removed_focus = None;
        let mut old_index = 0usize;
        let mut child = self.content.first_child();
        while let Some(w) = child {
            child = w.next_sibling();
            if (w.widget_name().starts_with("review-correction-")
                || w.widget_name().starts_with("review-change-"))
                && !rows.iter().any(|(_, _, card)| card == &w)
            {
                if control_has_focus(&w) {
                    removed_focus = Some(old_index);
                }
                self.content.remove(&w);
            }
            old_index += 1;
        }
        rows.sort_by_cached_key(|(at, kind, _)| {
            let mut c = ui.current.borrow_mut();
            let page = c
                .as_mut()
                .and_then(|d| d.session.layout().page_of(at))
                .unwrap_or(usize::MAX);
            let rank = match at.story {
                wordcraft_doc::StoryRef::Body => 1u8,
                wordcraft_doc::StoryRef::Part(id) => c
                    .as_ref()
                    .and_then(|d| d.session.doc.parts.get(&id))
                    .map_or(2, |p| match p.kind {
                        wordcraft_doc::PartKind::Header => 0,
                        wordcraft_doc::PartKind::Footer => 3,
                        _ => 2,
                    }),
            };
            (
                page,
                rank,
                at.path.0.clone(),
                at.off,
                match kind {
                    ReviewKind::Correction => 0u8,
                    ReviewKind::Change => 1,
                    ReviewKind::Comment => 2,
                },
            )
        });
        let mut previous: Option<gtk::Widget> = None;
        for (_, _, widget) in &rows {
            if widget.parent().is_none() {
                self.content.append(widget);
            }
            self.content.reorder_child_after(widget, previous.as_ref());
            previous = Some(widget.clone());
        }
        if let Some(index) = removed_focus {
            if let Some((_, _, card)) = rows.get(index.min(rows.len().saturating_sub(1))) {
                card.child_focus(gtk::DirectionType::TabForward);
            } else {
                self.filter.grab_focus();
            }
        }
        let problems = self.filter.selected() == ACCESSIBILITY
            && accessibility_review::refresh(&ui, &self.accessibility, &self.content);
        self.status.set_visible(rows.is_empty() && !problems);
        let checking = ui
            .spelling
            .borrow()
            .as_ref()
            .is_some_and(|s| s.checked.get() != document_identity(&ui));
        if checking && self.includes(ReviewKind::Correction) {
            self.status.set_text(wordcraft_gnome::t!("Checking…"));
        } else {
            let (title, text) = match self.filter.selected() {
                1 => (
                    wordcraft_gnome::t!("No Corrections"),
                    wordcraft_gnome::t!(
                        "Spelling and grammar mistakes appear here, in the languages that Leaf can check"
                    ),
                ),
                2 => (
                    wordcraft_gnome::t!("No Tracked Changes"),
                    wordcraft_gnome::t!(
                        "Choose Suggest in the document menu to keep your changes for review"
                    ),
                ),
                3 => (
                    wordcraft_gnome::t!("No Comments"),
                    wordcraft_gnome::t!("Select some text and press Ctrl+Alt+M to add one"),
                ),
                ACCESSIBILITY => (
                    wordcraft_gnome::t!("No Problems Found"),
                    wordcraft_gnome::t!(
                        "What makes the document hard to read for some people appears here"
                    ),
                ),
                _ => (
                    wordcraft_gnome::t!("Nothing to Review"),
                    wordcraft_gnome::t!("Corrections, tracked changes and comments appear here"),
                ),
            };
            set_empty(&self.status, title, &keys::text(text));
        }
        accessible_name(&self.content, wordcraft_gnome::t!("Review"));
        self.rebuilding.set(false);
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(s) = weak.upgrade() {
                let a = s.scroll.vadjustment();
                a.set_value(old_y.clamp(a.lower(), (a.upper() - a.page_size()).max(a.lower())));
            }
        });
    }
}
fn revision_card(
    ui: &Rc<Ui>,
    change: &revisions::Change,
    n: usize,
    identity: Option<(u64, u64)>,
) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 5);
    card.set_widget_name(&format!("review-change-{n}"));
    card.add_css_class("comment-thread");
    card.set_overflow(gtk::Overflow::Hidden);
    card.set_margin_top(2);
    card.set_margin_bottom(2);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 5);
    body.set_margin_top(8);
    body.set_margin_bottom(8);
    body.set_margin_start(6);
    body.set_margin_end(6);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    header.append(&review_type_icon(ReviewKind::Change));
    let kind = match change.kind.as_str() {
        "insert" => wordcraft_gnome::t!("Insertion"),
        "delete" => wordcraft_gnome::t!("Deletion"),
        "replace" => wordcraft_gnome::t!("Replacement"),
        "moveFrom" => wordcraft_gnome::t!("Moved From"),
        "moveTo" => wordcraft_gnome::t!("Moved To"),
        _ => wordcraft_gnome::t!("Formatting"),
    };
    let title = gtk::Label::new(Some(&wordcraft_gnome::i18n::interpolate(
        wordcraft_gnome::t!("{kind} — {author}"),
        &[
            ("kind", kind.into()),
            (
                "author",
                if change.author.is_empty() {
                    wordcraft_gnome::t!("Unknown Author").into()
                } else {
                    change.author.clone()
                },
            ),
        ],
    )));
    title.set_wrap(true);
    title.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    title.set_xalign(0.);
    title.set_max_width_chars(1);
    title.set_hexpand(true);
    title.add_css_class("heading");
    header.append(&title);
    body.append(&header);
    let go = gtk::Button::new();
    go.add_css_class("flat");
    go.set_widget_name(&format!("review-change-go-{n}"));
    let replacement = change
        .replacement()
        .map(|(old, new)| format!("{} → {}", old.trim_end(), new.trim_end()));
    let text = if let Some(replacement) = &replacement {
        replacement
    } else if change.text == "\n" {
        wordcraft_gnome::t!("Paragraph Break")
    } else if change.text.is_empty() {
        if change.description.is_empty() {
            kind
        } else {
            &change.description
        }
    } else {
        &change.text
    };
    let passage = gtk::Label::new(Some(text));
    passage.set_wrap(true);
    passage.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    passage.set_xalign(0.);
    passage.set_max_width_chars(1);
    passage.set_lines(3);
    passage.set_ellipsize(gtk::pango::EllipsizeMode::End);
    go.set_child(Some(&passage));
    accessible_name(&go, wordcraft_gnome::t!("Go to Change"));
    let weak = Rc::downgrade(ui);
    let target = change.clone();
    go.connect_clicked(move |_| {
        let Some(ui) = weak.upgrade().filter(|u| {
            !u.closed.get() && document_identity(u).map(|id| id.0) == identity.map(|id| id.0)
        }) else {
            return;
        };
        let result = ui
            .current
            .borrow_mut()
            .as_mut()
            .map(|d| revisions::select(&mut d.session, &target));
        if let Some(Err(e)) = result {
            ui.toasts.add_toast(toast(&e));
            return;
        }
        refresh_selection(&ui);
        caret_ensure_visible(&ui);
        ui.document_box.grab_focus();
    });
    body.append(&go);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    for (accept, label) in [
        (true, wordcraft_gnome::t!("Accept")),
        (false, wordcraft_gnome::t!("Reject")),
    ] {
        let button = gtk::Button::with_label(label);
        button.set_hexpand(true);
        button.set_widget_name(&format!(
            "review-{}-{n}",
            if accept { "accept" } else { "reject" }
        ));
        button.set_sensitive(
            ui.current
                .borrow()
                .as_ref()
                .is_some_and(|d| !wordcraft_engine::cmd::protect::enforced(&d.session.doc)),
        );
        let weak = Rc::downgrade(ui);
        let target = change.clone();
        button.connect_clicked(move |_| {
            let Some(ui) = weak.upgrade().filter(|u| {
                !u.closed.get() && document_identity(u).map(|id| id.0) == identity.map(|id| id.0)
            }) else {
                return;
            };
            let result = ui
                .current
                .borrow_mut()
                .as_mut()
                .map(|d| revisions::resolve(&mut d.session, &target, accept));
            match result {
                Some(Ok(())) => after_content_change(&ui),
                Some(Err(e)) => ui.toasts.add_toast(toast(&e)),
                _ => {}
            }
            if let Some(review) = ui.review.borrow().as_ref() {
                review.refresh_soon();
            }
        });
        actions.append(&button);
    }
    body.append(&actions);
    card.append(&body);
    card
}
pub(super) fn install_review(ui: &Rc<Ui>, toggle: &gtk::ToggleButton) -> Rc<ReviewPanel> {
    let annotations = ui.annotations.borrow().as_ref().unwrap().clone();
    ui.navigation_pages.remove(&annotations.scroll);
    if let Some(old) = ui.navigation_pages.child_by_name("proofing") {
        ui.navigation_pages.remove(&old);
    }
    let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    body.set_widget_name("review-panel");
    let filter = gtk::DropDown::from_strings(&[
        wordcraft_gnome::t!("All"),
        wordcraft_gnome::t!("Corrections"),
        wordcraft_gnome::t!("Changes"),
        wordcraft_gnome::t!("Comments"),
        wordcraft_gnome::t!("Accessibility"),
    ]);
    filter.set_widget_name("review-filter");
    filter.set_margin_start(6);
    filter.set_margin_end(6);
    filter.set_margin_top(6);
    filter.set_margin_bottom(6);
    accessible_name(&filter, wordcraft_gnome::t!("Review Filter"));
    filter.add_css_class("flat");
    filter.add_css_class("sidebar-choice");
    body.append(&filter);
    let status = gtk::Label::new(None);
    status.set_widget_name("review-status");
    status.set_wrap(true);
    status.set_margin_start(8);
    status.set_margin_end(8);
    body.append(&status);
    let all = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    all.set_widget_name("review-all-changes");
    all.set_homogeneous(true);
    all.set_margin_start(8);
    all.set_margin_end(8);
    all.set_visible(false);
    for (accept, label) in [
        (true, wordcraft_gnome::t!("Accept Changes")),
        (false, wordcraft_gnome::t!("Reject Changes")),
    ] {
        let button = gtk::Button::with_label(label);
        button.set_widget_name(if accept {
            "review-accept-all"
        } else {
            "review-reject-all"
        });
        let weak = Rc::downgrade(ui);
        button.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) {
                tools_change(&ui, |s| revisions::resolve_all(s, accept));
                ui.document_box.grab_focus();
            }
        });
        all.append(&button);
    }
    let marks = gtk::CheckButton::with_label(wordcraft_gnome::t!("Mark Changes in Text"));
    marks.set_widget_name("review-marks");
    marks.set_tooltip_text(Some(wordcraft_gnome::t!(
        "Turn off to read the text as it would be with every change accepted"
    )));
    marks.set_active(true);
    marks.set_margin_start(8);
    marks.set_margin_end(8);
    marks.set_visible(false);
    body.append(&marks);
    body.append(&all);
    // Keep one adjustment for the filter and results. The cards
    // retain their own container because rebuilding results must keep controls.
    if let Some(viewport) = annotations.scroll.child().and_downcast::<gtk::Viewport>() {
        viewport.set_child(None::<&gtk::Widget>);
    }
    body.append(&annotations.content);
    annotations.scroll.set_child(Some(&body));
    ui.navigation_pages
        .add_named(&annotations.scroll, Some("review"));
    let s = Rc::new(ReviewPanel {
        ui: Rc::downgrade(ui),
        toggle: toggle.clone(),
        filter,
        content: annotations.content.clone(),
        status,
        marks,
        all,
        scroll: annotations.scroll.clone(),
        rebuilding: Cell::new(false),
        pending: Debounce::default(),
        idle_pending: Cell::new(false),
        document: Cell::new(None),
        changes: RefCell::new(Vec::new()),
        accessibility: accessibility_review::Shown::default(),
    });
    let weak = Rc::downgrade(&s);
    toggle.connect_toggled(move |b| {
        if b.is_active() {
            if let Some(s) = weak.upgrade() {
                s.show(None);
            }
        }
    });
    let weak = Rc::downgrade(&s);
    s.marks.connect_toggled(move |b| {
        let Some(s) = weak.upgrade().filter(|s| !s.rebuilding.get()) else {
            return;
        };
        let Some(ui) = s.ui.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        let result = ui
            .current
            .borrow_mut()
            .as_mut()
            .map(|d| revisions::set_marked(&mut d.session, b.is_active()));
        match result {
            Some(Ok(())) => after_view_change(&ui),
            Some(Err(e)) => ui.toasts.add_toast(toast(&e)),
            None => {}
        }
    });
    // Search can cover Review while its mode tab remains selected. Activating
    // that same tab must return to Review even without an active-state change.
    let weak = Rc::downgrade(&s);
    toggle.connect_clicked(move |_| {
        if let Some(s) = weak.upgrade() {
            s.show(None);
        }
    });
    let weak = Rc::downgrade(&s);
    s.filter.connect_selected_notify(move |_| {
        if let Some(s) = weak.upgrade() {
            s.scroll.vadjustment().set_value(0.);
            s.refresh_soon();
        }
    });
    s
}
