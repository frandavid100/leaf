//! A discreet button in the header of a document that has parts Leaf neither shows nor keeps.
use super::*;
use wordcraft_gnome::losses::{self, Part};
use wordcraft_gnome::t;

pub(super) struct Losses {
    button: gtk::MenuButton,
    parts: gtk::Label,
    document: Cell<Option<u64>>,
}

impl Losses {
    pub(super) fn new() -> Self {
        let button = gtk::MenuButton::new();
        button.set_widget_name("losses-button");
        button.set_icon_name("dialog-warning-symbolic");
        button.set_tooltip_text(Some(t!("Unsupported Parts")));
        accessible_name(&button, t!("Unsupported Parts"));
        button.set_visible(false);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
        content.set_margin_start(12);
        content.set_margin_end(12);
        content.set_margin_top(12);
        content.set_margin_bottom(12);
        let text = |class: &str| {
            let label = gtk::Label::new(None);
            label.set_xalign(0.);
            label.set_wrap(true);
            label.set_max_width_chars(34);
            label.add_css_class(class);
            content.append(&label);
            label
        };
        text("heading").set_text(t!("Unsupported Parts"));
        text("body").set_text(t!(
            "Leaf does not show these parts as Word does, and saving the document leaves them out:"
        ));
        let parts = text("body");
        text("dim-label").set_text(t!("Save a copy to keep the original as it is."));
        let copy = gtk::Button::with_label(t!("Save a Copy…"));
        copy.set_widget_name("losses-copy");
        copy.set_action_name(Some("win.save-as"));
        content.append(&copy);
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
            parts,
            document: Cell::new(None),
        }
    }

    pub(super) fn button(&self) -> &gtk::MenuButton {
        &self.button
    }

    fn show(&self, parts: &[Part]) {
        let lines: Vec<_> = parts.iter().map(|p| format!("• {}", p.text())).collect();
        self.parts.set_text(&lines.join("\n"));
        self.button.set_visible(!parts.is_empty());
    }

    /// The file on disk is now what Leaf wrote.
    pub(super) fn clear(&self) {
        self.show(&[]);
    }

    /// The tab shows this document. The pages of the same one are often built again.
    pub(super) fn document(&self, id: u64) {
        if self.document.replace(Some(id)) != Some(id) {
            self.clear();
        }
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
    let path = path.to_path_buf();
    let weak = Rc::downgrade(ui);
    glib::spawn_future_local(async move {
        let Ok(file) = gio::spawn_blocking(move || losses::in_file(&path)).await else {
            return;
        };
        if file.is_empty() {
            return;
        }
        let still = || weak.upgrade().filter(|ui| document(ui) == opened);
        let Some(doc) =
            still().and_then(|ui| ui.current.borrow().as_ref().map(|d| d.session.doc.clone()))
        else {
            return;
        };
        let lost = gio::spawn_blocking(move || losses::lost(&file, &doc)).await;
        if let (Some(ui), Ok(lost)) = (still(), lost) {
            ui.losses.show(&lost);
        }
    });
}
