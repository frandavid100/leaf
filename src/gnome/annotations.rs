use super::*;
use posy_ui::{
    cards,
    thread::{Act, Content, Message, Thread},
};
use std::collections::HashMap;
use wordcraft_gnome::annotations as model;

/// Derived sidebar content; WordCraft owns annotation data and undo history.
/// The list has a card for each comment, and one opens to the whole panel.
pub(super) struct AnnotationPanel {
    ui: std::rc::Weak<Ui>,
    toggle: gtk::ToggleButton,
    pub(super) content: gtk::Box,
    pub(super) scroll: gtk::ScrolledWindow,
    pub(super) active: RefCell<HashSet<u32>>,
    document: Cell<Option<u64>>,
    pending: Cell<bool>,
    rendered: RefCell<Option<(u64, Vec<Listed>)>>,
    /// Built when the first comment opens.
    page: RefCell<Option<Rc<Thread>>>,
    pub(super) open: RefCell<Option<Opened>>,
    /// Replies left half written, by comment.
    drafts: RefCell<HashMap<u32, String>>,
}

/// What a card shows.
#[derive(Clone, PartialEq)]
struct Listed {
    comment: model::Comment,
    quote: String,
    replies: usize,
}

/// What the page shows: a comment, or the place of one being written. The place is a lease, so
/// moving the caret cannot retarget it.
#[derive(Clone)]
pub(super) enum Opened {
    Comment(u32),
    New {
        identity: (u64, u64),
        selection: wordcraft_engine::Selection,
        page_hint: usize,
        quote: String,
    },
}

impl AnnotationPanel {
    /// The document was clicked where there are comments.
    pub(super) fn reveal(self: &Rc<Self>, ids: Vec<u32>) {
        let Some(ui) = self.ui.upgrade() else { return };
        // What is being written has to stay.
        if self.is_writing() {
            return;
        }
        self.document.set(document_identity(&ui).map(|d| d.0));
        self.show();
        self.select(ids.iter().copied().collect());
        if let [id] = ids[..] {
            self.open(id);
            return;
        }
        let identity = document_identity(&ui);
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(std::time::Duration::from_millis(80), move || {
            let Some(panel) = weak.upgrade() else { return };
            let Some(ui) = panel.ui.upgrade() else { return };
            if document_identity(&ui) != identity {
                return;
            }
            if let Some(card) = ids
                .first()
                .and_then(|id| find_widget(&panel.content, &format!("comment-thread-{id}")))
            {
                if let Some(bounds) = card.compute_bounds(&panel.content) {
                    panel.scroll.vadjustment().set_value(bounds.y() as f64);
                }
            }
        });
    }
    pub(super) fn show(self: &Rc<Self>) {
        let Some(ui) = self.ui.upgrade().filter(|u| !u.closed.get()) else {
            return;
        };
        if let Some(review) = ui.review.borrow().as_ref() {
            review.show(Some(ReviewKind::Comment));
        }
    }

    pub(super) fn schedule(self: &Rc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        if let Some(review) = ui.review.borrow().as_ref() {
            review.schedule();
        }
        if self.open.borrow().is_none() || self.pending.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(panel) = weak.upgrade() {
                panel.pending.set(false);
                panel.sync_page();
            }
        });
    }

    pub(super) fn refresh(self: &Rc<Self>) {
        let Some(ui) = self.ui.upgrade().filter(|u| !u.closed.get()) else {
            return;
        };
        if let Some(review) = ui.review.borrow().as_ref() {
            if !review.rebuilding.get() {
                self.sync_page();
                review.refresh();
                return;
            }
        }
        if !self.toggle.is_active() {
            return;
        }
        let (listed, id) = {
            let value = ui.current.borrow();
            let Some(d) = value.as_ref() else { return };
            (listed(&d.session), d.session.document_id())
        };
        if self.document.replace(Some(id)) != Some(id) {
            self.active.borrow_mut().clear();
            self.drafts.borrow_mut().clear();
        }
        self.active
            .borrow_mut()
            .retain(|id| listed.iter().any(|c| c.comment.id == *id));
        let present = listed.iter().all(|c| {
            find_widget(&self.content, &format!("comment-thread-{}", c.comment.id)).is_some()
        });
        let signature = (id, listed);
        if present && self.rendered.borrow().as_ref() == Some(&signature) {
            return;
        }
        let same: Vec<_> = self
            .rendered
            .replace(Some(signature.clone()))
            .filter(|(old, _)| *old == id)
            .map_or_else(Vec::new, |(_, cards)| cards);
        let mut child = self.content.first_child();
        let mut kept = HashSet::new();
        while let Some(card) = child {
            child = card.next_sibling();
            let Some(id) = thread_id(&card) else { continue };
            let find = |list: &[Listed]| list.iter().find(|c| c.comment.id == id).cloned();
            if find(&same).is_some_and(|old| Some(old) == find(&signature.1)) {
                kept.insert(id);
            } else {
                self.content.remove(&card);
            }
        }
        for one in signature.1.iter().filter(|c| !kept.contains(&c.comment.id)) {
            self.content.append(&self.card(one));
        }
    }

    fn card(self: &Rc<Self>, listed: &Listed) -> gtk::Box {
        let comment = &listed.comment;
        let quote = about(&listed.quote).unwrap_or_default();
        let replies = reply_count(listed.replies);
        let (card, go) = cards::card(&cards::Card {
            icon: "comment-symbolic",
            kind: wordcraft_gnome::t!("Comment"),
            title: author(comment),
            text: &comment.text,
            details: &[
                &quote,
                &replies,
                if comment.resolved {
                    wordcraft_gnome::t!("Resolved")
                } else {
                    ""
                },
            ],
        });
        let id = comment.id;
        card.set_widget_name(&format!("comment-thread-{id}"));
        if comment.resolved {
            card.add_css_class("resolved");
        }
        if self.active.borrow().contains(&id) {
            card.add_css_class("selected");
        }
        go.set_widget_name(&format!("comment-go-{id}"));
        go.set_tooltip_text(Some(wordcraft_gnome::t!("Open Comment")));
        let weak = Rc::downgrade(self);
        go.connect_clicked(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.open(id);
                panel.go();
                if let Some(page) = panel.page.borrow().as_ref() {
                    page.focus();
                }
            }
        });
        card
    }

    /// Open a comment to the whole panel. The focus stays where it is.
    pub(super) fn open(self: &Rc<Self>, id: u32) {
        self.keep_draft();
        let page = self.page();
        page.write(
            self.drafts
                .borrow()
                .get(&id)
                .map_or("", |draft| draft.as_str()),
        );
        self.show_page(Opened::Comment(id));
    }

    /// Write a comment about the selection.
    pub(super) fn compose(self: &Rc<Self>) {
        let Some(ui) = self.ui.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        if !matches!(*self.open.borrow(), Some(Opened::New { .. })) || !self.on_page(&ui) {
            let Some(identity) = document_identity(&ui) else {
                return;
            };
            let new = {
                let current = ui.current.borrow();
                let Some(session) = current.as_ref().map(|d| &d.session) else {
                    return;
                };
                if model::can_comment(session) {
                    model::comment_place(session).map(|_| {
                        let mut selection = session.sel.clone();
                        let quote = match model::paragraph(session) {
                            Some((start, end, quote)) => {
                                (selection.anchor, selection.focus) = (start, end);
                                quote
                            }
                            None => model::selection_quote(session),
                        };
                        Opened::New {
                            identity,
                            selection,
                            page_hint: session.page_hint,
                            quote,
                        }
                    })
                } else {
                    Err(
                        wordcraft_gnome::t!("This annotation cannot be added or changed here.")
                            .into(),
                    )
                }
            };
            let new = match new {
                Ok(new) => new,
                Err(error) => {
                    ui.toasts.add_toast(toast(&error));
                    return;
                }
            };
            self.keep_draft();
            self.show();
            self.page().write("");
            self.show_page(new);
        }
        self.page().focus();
    }

    fn page(self: &Rc<Self>) -> Rc<Thread> {
        if let Some(page) = self.page.borrow().as_ref() {
            return page.clone();
        }
        let page = Rc::new(Thread::new());
        page.root.set_widget_name("comment-page");
        if let Some(ui) = self.ui.upgrade() {
            ui.navigation_pages.add_named(&page.root, Some("comment"));
        }
        let weak = Rc::downgrade(self);
        page.connect_act(move |act| {
            if let Some(panel) = weak.upgrade() {
                panel.act(act);
            }
        });
        self.page.replace(Some(page.clone()));
        page
    }

    fn on_page(&self, ui: &Ui) -> bool {
        ui.navigation_pages.visible_child_name().as_deref() == Some("comment")
    }

    /// A comment or a reply is half written, and in sight.
    fn is_writing(&self) -> bool {
        let written = self
            .page
            .borrow()
            .as_ref()
            .is_some_and(|page| !page.written().is_empty());
        written && self.ui.upgrade().is_some_and(|ui| self.on_page(&ui))
    }

    fn keep_draft(&self) {
        if let (Some(Opened::Comment(id)), Some(page)) =
            (self.open.borrow().as_ref(), self.page.borrow().as_ref())
        {
            let written = page.written();
            let mut drafts = self.drafts.borrow_mut();
            if written.is_empty() {
                drafts.remove(id);
            } else {
                drafts.insert(*id, written);
            }
        }
    }

    fn show_page(self: &Rc<Self>, opened: Opened) {
        let Some(ui) = self.ui.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        self.open.replace(Some(opened));
        self.sync_page();
        if self.open.borrow().is_some() {
            ui.navigation_pages.set_visible_child_name("comment");
        }
    }

    /// Back to the list.
    fn back(self: &Rc<Self>) {
        self.keep_draft();
        let Some(ui) = self.ui.upgrade() else { return };
        let opened = self.open.take();
        if !self.on_page(&ui) {
            return;
        }
        ui.navigation_pages.set_visible_child_name("review");
        self.refresh();
        let card = match opened {
            Some(Opened::Comment(id)) => find_widget(&self.content, &format!("comment-go-{id}")),
            _ => None,
        };
        match card {
            Some(card) => card.grab_focus(),
            None => ui.document_box.grab_focus(),
        };
    }

    /// The page follows the document: what changes, is undone or goes away.
    pub(super) fn sync_page(self: &Rc<Self>) {
        let Some(ui) = self.ui.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        let Some(opened) = self.open.borrow().clone() else {
            return;
        };
        let content = {
            let mut current = ui.current.borrow_mut();
            let Some(d) = current.as_mut() else { return };
            match &opened {
                Opened::Comment(id) => content(&mut d.session, *id),
                Opened::New {
                    identity,
                    selection,
                    quote,
                    ..
                } => (identity.0 == d.session.document_id()).then(|| Content {
                    title: about(quote)
                        .unwrap_or_else(|| wordcraft_gnome::t!("New Comment").to_string()),
                    place: page_name(&mut d.session, &selection.ordered().0),
                    hint: Some(wordcraft_gnome::t!("Write a Comment").into()),
                    ..Content::default()
                }),
            }
        };
        match content {
            Some(content) => self.page().set(content),
            None => self.back(),
        }
    }

    fn act(self: &Rc<Self>, act: Act) {
        let Some(ui) = self.ui.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        let Some(opened) = self.open.borrow().clone() else {
            return;
        };
        match (act, opened) {
            (Act::Back, _) => self.back(),
            (Act::Go, _) => self.go(),
            (Act::Send(said), Opened::Comment(id)) => {
                if tools_change(&ui, |s| model::reply(s, id, &said)) {
                    self.refresh();
                } else {
                    self.page().write(&said);
                }
            }
            (
                Act::Send(said),
                Opened::New {
                    identity,
                    selection,
                    page_hint,
                    ..
                },
            ) => {
                if document_identity(&ui) != Some(identity) {
                    ui.toasts.add_toast(toast(wordcraft_gnome::t!(
                        "The document has changed; try again."
                    )));
                    self.page().write(&said);
                    return;
                }
                let old = comment_ids(&ui);
                if !tools_change(&ui, |s| add(s, &selection, page_hint, &said)) {
                    self.page().write(&said);
                    return;
                }
                if let Some(id) = comment_ids(&ui).difference(&old).next() {
                    self.open.replace(Some(Opened::Comment(*id)));
                }
                self.refresh();
                // The comment is written: the next thing is the text.
                ui.document_box.grab_focus();
            }
            (Act::Resolve(value), Opened::Comment(id)) => {
                tools_change(&ui, |s| model::resolve(s, id, value));
                self.refresh();
            }
            (Act::Do(what), Opened::Comment(id)) => change(&ui, id, what),
            (Act::DoTo(id, what), _) => {
                if let Ok(id) = id.parse() {
                    change(&ui, id, what);
                }
            }
            _ => {}
        }
    }

    /// Show in the document what the open comment is about. The focus stays in the panel.
    fn go(&self) {
        let Some(ui) = self.ui.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        let result = {
            let mut current = ui.current.borrow_mut();
            let Some(d) = current.as_mut() else { return };
            match self.open.borrow().as_ref() {
                Some(Opened::Comment(id)) => model::goto_comment(&mut d.session, *id),
                Some(Opened::New {
                    identity,
                    selection,
                    ..
                }) if *identity == (d.session.document_id(), d.session.rev()) => {
                    selection::select_range(&mut d.session, &selection.anchor, &selection.focus)
                }
                _ => return,
            }
        };
        if let Err(error) = result {
            ui.toasts.add_toast(toast(&error));
            return;
        }
        refresh_selection(&ui);
        caret_ensure_visible(&ui);
    }

    pub(super) fn sync_caret(&self) {
        if !self.toggle.is_active() {
            return;
        }
        let Some(ui) = self.ui.upgrade() else { return };
        let root = {
            let value = ui.current.borrow();
            let Some(doc) = value.as_ref() else { return };
            let (start, _) = doc.session.sel.ordered();
            let roots = model::threads_at(&doc.session, &start);
            let active = self.active.borrow();
            roots
                .iter()
                .find(|root| active.contains(root))
                .copied()
                .or_else(|| roots.first().copied())
        };
        self.select(root.into_iter().collect());
    }

    /// Highlight the cards of the comments where the caret is.
    fn select(&self, active: HashSet<u32>) {
        if *self.active.borrow() == active {
            return;
        }
        let mut child = self.content.first_child();
        while let Some(card) = child {
            child = card.next_sibling();
            match thread_id(&card) {
                Some(id) if active.contains(&id) => card.add_css_class("selected"),
                Some(_) => card.remove_css_class("selected"),
                None => {}
            }
        }
        self.active.replace(active);
    }
}

fn thread_id(card: &gtk::Widget) -> Option<u32> {
    card.widget_name()
        .strip_prefix("comment-thread-")
        .and_then(|id| id.parse().ok())
}

fn author(comment: &model::Comment) -> &str {
    if comment.author.is_empty() {
        wordcraft_gnome::t!("Unknown Author")
    } else {
        &comment.author
    }
}

pub(super) fn reply_count(count: usize) -> String {
    match count {
        0 => String::new(),
        1 => wordcraft_gnome::t!("1 reply").into(),
        _ => wordcraft_gnome::i18n::interpolate(
            wordcraft_gnome::t!("{count} replies"),
            &[("count", count.to_string())],
        ),
    }
}

/// The words it is about, in quotes.
fn about(quote: &str) -> Option<String> {
    (!quote.is_empty()).then(|| {
        wordcraft_gnome::i18n::interpolate(
            wordcraft_gnome::t!("“{text}”"),
            &[("text", quote.to_string())],
        )
    })
}

pub(super) fn page_name(session: &mut Session, at: &Pos) -> String {
    session
        .layout()
        .page_of(at)
        .map_or_else(String::new, |page| {
            wordcraft_gnome::i18n::interpolate(
                wordcraft_gnome::t!("Page {number}"),
                &[("number", (page + 1).to_string())],
            )
        })
}

fn comment_ids(ui: &Ui) -> HashSet<u32> {
    ui.current
        .borrow()
        .as_ref()
        .map(|d| model::comments(&d.session))
        .unwrap_or_default()
        .iter()
        .map(|c| c.id)
        .collect()
}

/// One for each thread, in reading order. Orphans and cycles of imported files stay visible.
fn listed(session: &Session) -> Vec<Listed> {
    let comments = model::comments(session);
    let mut seen = HashSet::new();
    comments
        .iter()
        .map(|c| model::thread_root(&comments, c.id))
        .filter(|root| seen.insert(*root))
        .filter_map(|root| {
            let comment = comments.iter().find(|c| c.id == root)?.clone();
            Some(Listed {
                quote: model::comment_quote(session, &comment),
                replies: model::thread(&comments, root).len() - 1,
                comment,
            })
        })
        .collect()
}

fn content(session: &mut Session, id: u32) -> Option<Content> {
    let comments = model::comments(session);
    let root = comments.iter().find(|c| c.id == id)?;
    let writable = model::can_comment(session);
    let more = || {
        if writable {
            vec![
                ("edit", wordcraft_gnome::t!("Edit Comment…").to_string()),
                ("delete", wordcraft_gnome::t!("Delete Comment…").to_string()),
            ]
        } else {
            Vec::new()
        }
    };
    let messages = model::thread(&comments, id)
        .iter()
        .map(|c| {
            let date = glib::DateTime::from_iso8601(&c.date, None)
                .and_then(|date| date.to_local())
                .ok();
            Message {
                id: c.id.to_string(),
                author: author(c).into(),
                when: date.as_ref().and_then(cards::ago).unwrap_or_default(),
                date: date
                    .and_then(|date| date.format("%x %X").ok())
                    .map_or_else(String::new, Into::into),
                text: c.text.clone(),
                own: !c.author.is_empty() && c.author == session.author,
                more: more(),
            }
        })
        .collect();
    let quote = model::comment_quote(session, root);
    let place = model::anchor_in(&comments, id);
    Some(Content {
        title: about(&quote).unwrap_or_else(|| wordcraft_gnome::t!("Comment").to_string()),
        place: place.map_or_else(String::new, |at| page_name(session, &at)),
        messages,
        resolved: writable.then_some(root.resolved),
        more: more(),
        hint: writable.then(|| wordcraft_gnome::t!("Reply").to_string()),
    })
}

/// Add a comment where it was asked for, wherever the caret is now.
fn add(
    session: &mut Session,
    at: &wordcraft_engine::Selection,
    page_hint: usize,
    text: &str,
) -> Result<(), String> {
    let (previous, previous_page) = (session.sel.clone(), session.page_hint);
    let result = selection::select_range(session, &at.anchor, &at.focus).and_then(|()| {
        session.page_hint = page_hint;
        model::add_comment(session, text)
    });
    if result.is_err() {
        let _ = selection::select_range(session, &previous.anchor, &previous.focus);
        session.page_hint = previous_page;
    }
    result
}

fn change(ui: &Rc<Ui>, id: u32, what: &str) {
    match what {
        "edit" => {
            show_annotation_dialog(ui, AnnotationEdit::Edit(id));
        }
        _ => delete_comment(ui, id),
    }
}

fn annotation_label(text: &str, dim: bool) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_max_width_chars(1);
    if dim {
        label.add_css_class("dim-label");
    }
    label
}

fn annotation_button(icon: &str, label: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.add_css_class("flat");
    button.set_tooltip_text(Some(label));
    accessible_name(&button, label);
    button
}

fn annotation_navigate(ui: &Rc<Ui>, f: impl FnOnce(&mut Session) -> Result<(), String>) {
    let result = {
        let mut value = ui.current.borrow_mut();
        let Some(d) = value.as_mut() else { return };
        f(&mut d.session)
    };
    if let Err(e) = result {
        ui.toasts.add_toast(toast(&e));
        return;
    }
    refresh_selection(ui);
    caret_ensure_visible(ui);
    if ui.sidebar.is_collapsed() {
        ui.sidebar_button.set_active(false);
    }
    ui.document_box.grab_focus();
}

pub(super) fn bookmark_row(ui: &Rc<Ui>, name: &str) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    let go = gtk::Button::new();
    let label = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    label.append(&gtk::Image::from_icon_name("bookmark-new-symbolic"));
    let text = annotation_label(name, false);
    text.add_css_class("bookmark-name");
    text.set_hexpand(true);
    label.append(&text);
    go.set_child(Some(&label));
    go.set_hexpand(true);
    go.add_css_class("flat");
    go.set_widget_name(&format!("bookmark-go-{name}"));
    row.append(&go);
    let remove = annotation_button(
        "user-trash-symbolic",
        wordcraft_gnome::t!("Delete Bookmark"),
    );
    remove.set_widget_name(&format!("bookmark-delete-{name}"));
    remove.set_sensitive(
        ui.current
            .borrow()
            .as_ref()
            .is_some_and(|d| model::can_bookmark(&d.session)),
    );
    row.append(&remove);
    let identity = document_identity(ui);
    let weak = Rc::downgrade(ui);
    let n = name.to_string();
    go.connect_clicked(move |_| {
        if let Some(ui) = annotation_target(&weak, identity) {
            annotation_navigate(&ui, |s| model::goto_bookmark(s, &n));
        }
    });
    let weak = Rc::downgrade(ui);
    let n = name.to_string();
    remove.connect_clicked(move |_| {
        if let Some(ui) = annotation_target(&weak, identity) {
            tools_change(&ui, |s| model::delete_bookmark(s, &n));
        }
    });
    row
}

pub(super) fn annotation_target(
    weak: &std::rc::Weak<Ui>,
    identity: Option<(u64, u64)>,
) -> Option<Rc<Ui>> {
    let ui = weak.upgrade().filter(|u| !u.closed.get())?;
    if document_identity(&ui) != identity {
        ui.toasts.add_toast(toast(wordcraft_gnome::t!(
            "The document has changed; try again."
        )));
        if let Some(panel) = ui.annotations.borrow().as_ref() {
            panel.schedule();
        }
        if let Some(panel) = ui.outline.borrow().as_ref() {
            panel.schedule();
        }
        return None;
    }
    Some(ui)
}

fn delete_comment(ui: &Rc<Ui>, id: u32) {
    if tools_change(ui, |s| model::delete_comment(s, id)) {
        offer_undo(ui, wordcraft_gnome::t!("Comment Deleted"));
    }
}

pub(super) fn install_annotations(ui: &Rc<Ui>, toggle: &gtk::ToggleButton) -> Rc<AnnotationPanel> {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_margin_start(6);
    content.set_margin_end(6);
    content.set_margin_bottom(12);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_widget_name("comments-panel");
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_child(Some(&content));
    ui.navigation_pages.add_named(&scroll, Some("annotations"));
    let panel = Rc::new(AnnotationPanel {
        ui: Rc::downgrade(ui),
        toggle: toggle.clone(),
        content,
        scroll,
        active: RefCell::new(HashSet::new()),
        document: Cell::new(None),
        rendered: RefCell::new(None),
        pending: Cell::new(false),
        page: RefCell::default(),
        open: RefCell::default(),
        drafts: RefCell::default(),
    });
    panel
}

pub(super) fn compose_comment(ui: &Rc<Ui>) {
    let panel = ui.annotations.borrow().as_ref().cloned();
    if let Some(panel) = panel {
        panel.compose();
    }
}
