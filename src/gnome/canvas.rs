use super::*;

// The actual visible canvas implements GtkAccessibleText. This is a derived,
// read-only view of WordCraft, not a hidden GtkTextView or an editing surrogate.
pub(super) mod document_canvas {
    use super::*;
    use gtk::subclass::prelude::*;
    use wordcraft_doc::StoryRef;
    use wordcraft_gnome::accessible_text::{Place, TextIndex};

    #[derive(Default)]
    struct State {
        identity: Option<(u64, u64, StoryRef)>,
        text: TextIndex,
        caret: u32,
        selection: Option<(u32, u32)>,
        readonly: bool,
        place: Place,
        /// The letters' formatting the toolbar showed last, and for which text.
        format: Option<(
            u64,
            wordcraft_doc::Pos,
            wordcraft_doc::Pos,
            [Option<bool>; 4],
        )>,
    }
    mod imp {
        use super::*;
        #[derive(Default)]
        pub struct DocumentCanvas {
            pub(super) state: RefCell<State>,
            pub(super) ui: RefCell<std::rc::Weak<Ui>>,
            pub(super) sync_pending: Cell<bool>,
        }
        #[glib::object_subclass]
        impl ObjectSubclass for DocumentCanvas {
            const NAME: &'static str = "LeafDocumentCanvas";
            type Type = super::DocumentCanvas;
            type ParentType = gtk::Fixed;
            type Interfaces = (gtk::AccessibleText,);
            fn class_init(class: &mut Self::Class) {
                class.set_accessible_role(gtk::AccessibleRole::TextBox);
            }
        }
        impl ObjectImpl for DocumentCanvas {}
        impl WidgetImpl for DocumentCanvas {
            fn snapshot(&self, snapshot: &gtk::Snapshot) {
                visible_children::snapshot_visible(self.obj().upcast_ref(), snapshot);
                if let Some(ui) = self.ui.borrow().upgrade() {
                    snapshot_caret(&ui, self.obj().upcast_ref(), snapshot);
                }
            }
        }
        impl FixedImpl for DocumentCanvas {}
        impl AccessibleTextImpl for DocumentCanvas {
            fn contents(&self, start: u32, end: u32) -> Option<glib::Bytes> {
                let state = self.state.borrow();
                let text = state.text.contents(start, end)?;
                // GtkAccessibleText's UTF-8 GBytes contract includes a final NUL.
                let mut bytes = Vec::with_capacity(text.len() + 1);
                bytes.extend_from_slice(text.as_bytes());
                bytes.push(0);
                Some(glib::Bytes::from_owned(bytes))
            }
            fn contents_at(
                &self,
                offset: u32,
                granularity: gtk::AccessibleTextGranularity,
            ) -> Option<(u32, u32, glib::Bytes)> {
                let range = {
                    let state = self.state.borrow();
                    match granularity {
                        gtk::AccessibleTextGranularity::Character => state.text.character(offset),
                        gtk::AccessibleTextGranularity::Word => state.text.word(offset),
                        gtk::AccessibleTextGranularity::Sentence => state.text.sentence(offset),
                        gtk::AccessibleTextGranularity::Paragraph => state.text.paragraph(offset),
                        gtk::AccessibleTextGranularity::Line => {
                            let ui = self.ui.borrow().upgrade()?;
                            let mut current = ui.current.try_borrow_mut().ok()?;
                            state.text.line(&mut current.as_mut()?.session, offset)
                        }
                        _ => None,
                    }
                }?;
                Some((range.0, range.1, self.contents(range.0, range.1)?))
            }
            fn caret_position(&self) -> u32 {
                self.state.borrow().caret
            }
            fn selection(&self) -> Vec<gtk::AccessibleTextRange> {
                self.state
                    .borrow()
                    .selection
                    .map(|(a, b)| gtk::AccessibleTextRange::new(a as usize, (b - a) as usize))
                    .into_iter()
                    .collect()
            }
            fn attributes(
                &self,
                offset: u32,
            ) -> Vec<(gtk::AccessibleTextRange, glib::GString, glib::GString)> {
                let state = self.state.borrow();
                let ui = self.ui.borrow().upgrade();
                let current = ui.as_ref().and_then(|ui| ui.current.try_borrow().ok());
                let session = current
                    .as_ref()
                    .and_then(|current| current.as_ref())
                    .map(|doc| &doc.session)
                    // The text read may still be the one before the last change.
                    .filter(|s| {
                        state.identity == Some((s.document_id(), s.rev(), s.sel.focus.story))
                    });
                let found = session.and_then(|s| state.text.attributes(&s.doc, offset));
                // GTK reads the first name without looking if there is one, so a list with
                // nothing in it closes the program.
                let (start, end, all) = found.unwrap_or_else(|| {
                    let all = vec![("style", "normal".to_owned())];
                    (offset, offset.saturating_add(1), all)
                });
                let range = gtk::AccessibleTextRange::new(start as usize, (end - start) as usize);
                all.into_iter()
                    .map(|(name, value)| (range, name.into(), value.into()))
                    .collect()
            }
            fn default_attributes(&self) -> Vec<(glib::GString, glib::GString)> {
                vec![(
                    "editable".into(),
                    if self.state.borrow().readonly {
                        "false"
                    } else {
                        "true"
                    }
                    .into(),
                )]
            }
        }
    }
    glib::wrapper! {
        pub struct DocumentCanvas(ObjectSubclass<imp::DocumentCanvas>)
        @extends gtk::Fixed,gtk::Widget,
        @implements gtk::Accessible,gtk::AccessibleText,gtk::Buildable,gtk::ConstraintTarget;
    }
    impl DocumentCanvas {
        pub fn new() -> Self {
            glib::Object::new()
        }
        pub(in crate::gnome) fn bind(&self, ui: &Rc<Ui>) {
            self.imp().ui.replace(Rc::downgrade(ui));
        }
        pub(in crate::gnome) fn reset(&self) {
            let len = self.imp().state.borrow().text.len();
            if len > 0 {
                self.update_contents(gtk::AccessibleTextContentChange::Remove, 0, len);
            }
            self.imp().state.replace(State::default());
            self.update_caret_position();
            self.update_selection_bound();
        }
        /// [`Self::sync`], after the next frame when the text changed: it reads the whole
        /// document, and what was typed must not wait for that to be on screen.
        pub(in crate::gnome) fn sync_soon(&self, ui: &Rc<Ui>) {
            let known = ui.current.try_borrow().ok().and_then(|current| {
                let s = &current.as_ref()?.session;
                Some((s.document_id(), s.rev(), s.sel.focus.story))
            });
            let read = self.imp().state.borrow().identity;
            if read.is_none() || known == read {
                self.sync(ui);
                return;
            }
            if self.imp().sync_pending.replace(true) {
                return;
            }
            let ui = Rc::downgrade(ui);
            let after_drawing = glib::Priority::from(gdk::ffi::GDK_PRIORITY_REDRAW + 5);
            glib::idle_add_local_full(after_drawing, move || {
                if let Some(ui) = ui.upgrade().filter(|u| !u.closed.get()) {
                    ui.document_box.imp().sync_pending.set(false);
                    ui.document_box.sync(&ui);
                }
                glib::ControlFlow::Break
            });
        }
        pub(in crate::gnome) fn sync(&self, ui: &Rc<Ui>) {
            let (identity, next, caret, selection, readonly, place) = {
                let Ok(current) = ui.current.try_borrow() else {
                    return;
                };
                let Some(doc) = current.as_ref() else {
                    return;
                };
                let s = &doc.session;
                let identity = (s.document_id(), s.rev(), s.sel.focus.story);
                let state = self.imp().state.borrow();
                let next = (state.identity != Some(identity))
                    .then(|| TextIndex::new(&s.doc, s.sel.focus.story));
                let text = next.as_ref().unwrap_or(&state.text);
                let caret = text.offset(&s.sel.focus).unwrap_or(0);
                let selection = text.selection(s);
                let readonly = s
                    .doc
                    .settings
                    .protection
                    .as_deref()
                    .is_some_and(|p| matches!(p, "readOnly" | "comments" | "forms"));
                (identity, next, caret, selection, readonly, Place::of(s))
            };
            let change = next
                .as_ref()
                .and_then(|n| self.imp().state.borrow().text.change(n));
            // No RefCell borrow is held while GTK emits synchronous notifications:
            // clients must be able to query the OLD deletion and NEW insertion.
            if let Some(c) = change.filter(|c| c.old_end > c.start) {
                self.update_contents(gtk::AccessibleTextContentChange::Remove, c.start, c.old_end);
            }
            let (caret_changed, selection_changed, readonly_changed, news) = {
                let mut state = self.imp().state.borrow_mut();
                let same = state.identity.is_some_and(|i| i.0 == identity.0);
                let news = place.news(&state.place).filter(|_| same);
                let changed = (
                    state.caret != caret,
                    state.selection != selection,
                    state.readonly != readonly,
                    news,
                );
                state.place = place;
                if let Some(next) = next {
                    state.text = next;
                }
                state.identity = Some(identity);
                state.caret = caret;
                state.selection = selection;
                state.readonly = readonly;
                changed
            };
            if let Some(c) = change.filter(|c| c.new_end > c.start) {
                self.update_contents(gtk::AccessibleTextContentChange::Insert, c.start, c.new_end);
            }
            if caret_changed {
                self.update_caret_position();
            }
            if selection_changed {
                self.update_selection_bound();
            }
            if readonly_changed {
                self.update_property(&[gtk::accessible::Property::ReadOnly(readonly)]);
            }
            if let Some(news) = news {
                self.say(&news);
            }
        }
        /// Tell a screen reader what it can't know from the text.
        fn say(&self, news: &str) {
            // GTK's contexts for tests have no way to announce, and it calls it without looking.
            // There may be no context at all, which the binding doesn't expect.
            use glib::translate::{FromGlibPtrFull, ToGlibPtr};
            let accessible: &gtk::Accessible = self.upcast_ref();
            let context: Option<gtk::ATContext> = unsafe {
                Option::from_glib_full(gtk::ffi::gtk_accessible_get_at_context(
                    accessible.to_glib_none().0,
                ))
            };
            // AccessKit is for Windows and macOS, where GTK 4.24 still announces nothing.
            let readers = ["GtkAtSpiContext", "GtkAccessKitContext"];
            let reader = context.is_some_and(|c| readers.contains(&c.type_().name()));
            if reader && self.has_focus() {
                self.announce(news, gtk::AccessibleAnnouncementPriority::Medium);
            }
        }
        /// Say that the bold, for example, is now on, when the same text had it off: nothing
        /// else tells a screen reader that the shortcut did something.
        pub(in crate::gnome) fn sync_format(&self, ui: &Rc<Ui>, letters: &serde_json::Value) {
            let on = |name: &str| letters.get(name).and_then(|v| v.as_bool());
            let underline = letters.get("underline").and_then(|v| v.as_str());
            let now = [
                on("bold"),
                on("italic"),
                underline.map(|line| line != "none"),
                on("strike"),
            ];
            let key = ui.current.try_borrow().ok().and_then(|current| {
                let s = &current.as_ref()?.session;
                Some((s.document_id(), s.sel.anchor.clone(), s.sel.focus.clone()))
            });
            let Some((document, anchor, focus)) = key else {
                return;
            };
            let next = (document, anchor, focus, now);
            let old = self.imp().state.borrow_mut().format.replace(next.clone());
            let Some(old) = old.filter(|o| (o.0, &o.1, &o.2) == (next.0, &next.1, &next.2)) else {
                return;
            };
            let names = [
                wordcraft_gnome::t!("Bold"),
                wordcraft_gnome::t!("Italic"),
                wordcraft_gnome::t!("Underline"),
                wordcraft_gnome::t!("Strikethrough"),
            ];
            for ((name, old), now) in names.into_iter().zip(old.3).zip(now) {
                let Some(now) = now.filter(|_| now != old) else {
                    continue;
                };
                let state = if now {
                    wordcraft_gnome::t!("On")
                } else {
                    wordcraft_gnome::t!("Off")
                };
                self.say(&wordcraft_gnome::i18n::interpolate(
                    wordcraft_gnome::t!("{label}: {value}"),
                    &[("label", name.into()), ("value", state.into())],
                ));
            }
        }
    }
}
pub(super) use document_canvas::DocumentCanvas;

/// What is drawn over a page: highlights, handles and cues. Most pages have none, and then it
/// gives GTK nothing to draw, instead of an empty drawing as large as the page.
mod page_overlay {
    use super::*;
    use gtk::subclass::prelude::*;
    mod imp {
        use super::*;
        #[derive(Default)]
        pub struct PageOverlay {
            pub(super) page: std::cell::OnceCell<(std::rc::Weak<Ui>, usize)>,
        }
        #[glib::object_subclass]
        impl ObjectSubclass for PageOverlay {
            const NAME: &'static str = "LeafPageOverlay";
            type Type = super::PageOverlay;
            type ParentType = gtk::DrawingArea;
        }
        impl ObjectImpl for PageOverlay {}
        impl WidgetImpl for PageOverlay {
            fn snapshot(&self, snapshot: &gtk::Snapshot) {
                let used = self
                    .page
                    .get()
                    .and_then(|(ui, page)| Some(overlay_used(&ui.upgrade()?, *page)));
                if used.unwrap_or(true) {
                    self.parent_snapshot(snapshot);
                }
            }
        }
        impl DrawingAreaImpl for PageOverlay {}
    }
    glib::wrapper! {
        pub struct PageOverlay(ObjectSubclass<imp::PageOverlay>)
        @extends gtk::DrawingArea, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
    }
    impl PageOverlay {
        pub(in crate::gnome) fn new(ui: &Rc<Ui>, page: usize) -> Self {
            let overlay: Self = glib::Object::new();
            let _ = overlay.imp().page.set((Rc::downgrade(ui), page));
            overlay
        }
    }
}
pub(super) use page_overlay::PageOverlay;
