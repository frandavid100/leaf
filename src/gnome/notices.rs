//! What stays true about the open document, in one banner above its pages.
use super::*;
use wordcraft_gnome::t;

/// The first one is the most important: only one is shown at a time.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Kind {
    NotSaved,
    Changed,
    ReadOnly,
    Fonts,
}

struct Notice {
    kind: Kind,
    text: String,
    button: &'static str,
    run: Rc<dyn Fn(&Rc<Ui>)>,
}

pub(super) struct Notices {
    banner: adw::Banner,
    all: RefCell<Vec<Notice>>,
}

impl Notices {
    pub(super) fn new() -> Self {
        let banner = adw::Banner::new("");
        banner.set_widget_name("document-notice");
        // File and font names can contain characters that Pango reads as markup.
        banner.set_use_markup(false);
        Self {
            banner,
            all: RefCell::default(),
        }
    }

    pub(super) fn banner(&self) -> &adw::Banner {
        &self.banner
    }

    fn refresh(&self) {
        let all = self.all.borrow();
        if let Some(first) = all.iter().min_by_key(|notice| notice.kind) {
            self.banner.set_title(&first.text);
            self.banner.set_button_label(Some(first.button));
        }
        self.banner.set_revealed(!all.is_empty());
    }

    pub(super) fn show(
        &self,
        kind: Kind,
        text: String,
        button: &'static str,
        run: impl Fn(&Rc<Ui>) + 'static,
    ) {
        self.all.borrow_mut().retain(|notice| notice.kind != kind);
        self.all.borrow_mut().push(Notice {
            kind,
            text,
            button,
            run: Rc::new(run),
        });
        self.refresh();
    }

    pub(super) fn hide(&self, kind: Kind) {
        self.all.borrow_mut().retain(|notice| notice.kind != kind);
        self.refresh();
    }

    pub(super) fn shows(&self, kind: Kind) -> bool {
        self.all.borrow().iter().any(|notice| notice.kind == kind)
    }

    /// The tab shows another document.
    pub(super) fn clear(&self) {
        self.all.borrow_mut().clear();
        self.refresh();
    }
}

pub(super) fn install(ui: &Rc<Ui>) {
    let weak = Rc::downgrade(ui);
    ui.notices.banner.connect_button_clicked(move |_| {
        let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        let run = {
            let all = ui.notices.all.borrow();
            all.iter()
                .min_by_key(|notice| notice.kind)
                .map(|notice| notice.run.clone())
        };
        if let Some(run) = run {
            run(&ui);
        }
    });
}

pub(super) fn save_elsewhere(ui: &Rc<Ui>) {
    if let Some(host) = ui.host.upgrade() {
        save_document(ui, &host.window, true, Box::new(|| {}));
    }
}

/// Say that a file cannot be written when it is opened, not after working on it.
pub(super) fn check_writable(ui: &Ui, path: &Path) {
    let attribute = gio::FILE_ATTRIBUTE_ACCESS_CAN_WRITE;
    let writable = gio::File::for_path(path)
        .query_info(
            attribute,
            gio::FileQueryInfoFlags::NONE,
            None::<&gio::Cancellable>,
        )
        .is_ok_and(|info| !info.has_attribute(attribute) || info.boolean(attribute));
    // Web pages, plain text and older Word files are never written over, so it makes no difference to them.
    if writable || wordcraft_gnome::is_imported(path) {
        ui.notices.hide(Kind::ReadOnly);
        return;
    }
    ui.notices.show(
        Kind::ReadOnly,
        t!("This file is read-only. Save a copy to keep your changes.").into(),
        t!("Save a Copy…"),
        save_elsewhere,
    );
}
