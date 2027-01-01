//! A discreet button in the header of a document that has parts Leaf neither shows nor keeps,
//! or, in an ODT file, parts that other applications won't show.
use super::*;
use wordcraft_gnome::losses::{self, Part};
use wordcraft_gnome::t;

/// A sentence and the parts it is about.
struct Section {
    text: gtk::Label,
    parts: gtk::Label,
}

impl Section {
    fn show(&self, text: &str, parts: &[Part]) {
        let lines: Vec<_> = parts.iter().map(|p| format!("• {}", p.text())).collect();
        self.text.set_text(text);
        self.parts.set_text(&lines.join("\n"));
        for label in [&self.text, &self.parts] {
            label.set_visible(!parts.is_empty());
        }
    }
}

pub(super) struct Losses {
    button: gtk::MenuButton,
    title: gtk::Label,
    lost: Section,
    hint: gtk::Box,
    hint_text: gtk::Label,
    copy: gtk::Button,
    only: Section,
    document: Cell<Option<u64>>,
}

impl Losses {
    pub(super) fn new() -> Self {
        let button = gtk::MenuButton::new();
        button.set_widget_name("losses-button");
        button.set_visible(false);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
        content.set_margin_start(12);
        content.set_margin_end(12);
        content.set_margin_top(12);
        content.set_margin_bottom(12);
        let text = |to: &gtk::Box, class: &str| {
            let label = gtk::Label::new(None);
            label.set_xalign(0.);
            label.set_wrap(true);
            label.set_max_width_chars(34);
            label.add_css_class(class);
            to.append(&label);
            label
        };
        let section = || Section {
            text: text(&content, "body"),
            parts: text(&content, "body"),
        };
        let title = text(&content, "heading");
        let lost = section();
        let hint = gtk::Box::new(gtk::Orientation::Vertical, 12);
        content.append(&hint);
        let hint_text = text(&hint, "dim-label");
        let only = section();
        let copy = gtk::Button::with_label(t!("Save a Copy…"));
        copy.set_widget_name("losses-copy");
        copy.set_action_name(Some("win.save-as"));
        hint.append(&copy);
        let popover = gtk::Popover::new();
        popover.set_child(Some(&content));
        let weak = popover.downgrade();
        copy.connect_clicked(move |_| {
            if let Some(popover) = weak.upgrade() {
                popover.popdown();
            }
        });
        button.set_popover(Some(&popover));
        Self {
            button,
            title,
            lost,
            hint,
            hint_text,
            copy,
            only,
            document: Cell::new(None),
        }
    }

    pub(super) fn button(&self) -> &gtk::MenuButton {
        &self.button
    }

    fn show(&self, found: &Found) {
        let (title, icon) = if found.lost.is_empty() {
            (t!("Shown Only in Leaf"), "dialog-information-symbolic")
        } else {
            (t!("Unsupported Parts"), "dialog-warning-symbolic")
        };
        self.title.set_text(title);
        self.button.set_icon_name(icon);
        self.button.set_tooltip_text(Some(title));
        accessible_name(&self.button, title);
        let lost = if found.odt {
            t!(
                "Leaf does not show these parts completely, and changing the text around them can remove them:"
            )
        } else {
            t!(
                "Leaf does not show these parts as Word does, and saving the document leaves them out:"
            )
        };
        self.lost.show(lost, &found.lost);
        self.hint.set_visible(!found.lost.is_empty());
        self.hint_text.set_text(if found.doc {
            t!("Leaf saves a new DOCX file, and the original stays as it is.")
        } else {
            t!("Save a copy to keep the original as it is.")
        });
        self.copy.set_visible(!found.doc);
        self.only.show(
            t!(
                "Leaf keeps these parts in the file, but other applications will not show them, or will show them as plain text:"
            ),
            &found.only,
        );
        self.button
            .set_visible(!found.lost.is_empty() || !found.only.is_empty());
    }

    fn clear(&self) {
        self.show(&Found::default());
    }

    /// The tab shows this document. The pages of the same one are often built again.
    pub(super) fn document(&self, id: u64) {
        if self.document.replace(Some(id)) != Some(id) {
            self.clear();
        }
    }
}

#[derive(Default)]
struct Found {
    odt: bool,
    /// An older Word file, which Leaf never writes over.
    doc: bool,
    lost: Vec<Part>,
    /// What only Leaf shows of an ODT file.
    only: Vec<Part>,
}

/// The file on disk is now what Leaf wrote.
pub(super) fn saved(ui: &Rc<Ui>, path: &Path) {
    if losses::is_odt(path) {
        check(ui, path);
    } else {
        ui.losses.clear();
    }
}

/// Compare a file that was just opened with what saving would write, away from the interface.
pub(super) fn check(ui: &Rc<Ui>, path: &Path) {
    let document = |ui: &Ui| {
        ui.current
            .borrow()
            .as_ref()
            .map(|d| d.session.document_id())
    };
    let opened = document(ui);
    let (odt, old) = (losses::is_odt(path), losses::is_doc(path));
    let path = path.to_path_buf();
    let weak = Rc::downgrade(ui);
    glib::spawn_future_local(async move {
        let Ok(file) = gio::spawn_blocking(move || losses::in_file(&path)).await else {
            return;
        };
        if file.is_empty() && !odt {
            return;
        }
        let still = || weak.upgrade().filter(|ui| document(ui) == opened);
        let Some(doc) =
            still().and_then(|ui| ui.current.borrow().as_ref().map(|d| d.session.doc.clone()))
        else {
            return;
        };
        let found = gio::spawn_blocking(move || Found {
            odt,
            doc: old,
            lost: losses::lost(&file, &doc, odt),
            only: if odt {
                losses::only_for_leaf(&doc)
            } else {
                Vec::new()
            },
        })
        .await;
        if let (Some(ui), Ok(found)) = (still(), found) {
            ui.losses.show(&found);
        }
    });
}
