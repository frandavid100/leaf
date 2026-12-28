//! Work that can take a while: nothing is shown at first, then what is happening and Cancel.
use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
};

pub(super) struct Task {
    cancelled: Arc<AtomicBool>,
    dialog: Rc<RefCell<Option<adw::AlertDialog>>>,
    wait: Rc<RefCell<Option<glib::SourceId>>>,
    /// Thousandths already done; zero while it is not known.
    progress: Arc<AtomicU32>,
}

impl Task {
    pub(super) fn start(host: &Workspace, text: &str) -> Self {
        let cancelled = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU32::new(0));
        let dialog = Rc::new(RefCell::new(None));
        let wait = Rc::new(RefCell::new(None));
        let bar = gtk::ProgressBar::new();
        accessible_name(&bar, text);
        let window = host.window.downgrade();
        let (stop, shown, waiting) = (cancelled.clone(), dialog.clone(), wait.clone());
        let (text, done) = (text.to_owned(), progress.clone());
        let source =
            glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
                waiting.borrow_mut().take();
                let Some(window) = window.upgrade() else {
                    return;
                };
                let alert = adw::AlertDialog::new(Some(&text), None);
                alert.set_widget_name("progress");
                alert.set_extra_child(Some(&bar));
                alert.add_response("cancel", wordcraft_gnome::t!("Cancel"));
                alert.set_close_response("cancel");
                alert.connect_response(None, move |_, _| stop.store(true, Ordering::Release));
                let weak = bar.downgrade();
                glib::timeout_add_local(std::time::Duration::from_millis(100), move || match weak
                    .upgrade()
                    .filter(|bar| bar.root().is_some())
                {
                    Some(bar) => {
                        match done.load(Ordering::Acquire) {
                            0 => bar.pulse(),
                            done => bar.set_fraction(f64::from(done) / 1000.0),
                        }
                        glib::ControlFlow::Continue
                    }
                    None => glib::ControlFlow::Break,
                });
                alert.present(Some(&window));
                shown.replace(Some(alert));
            });
        wait.replace(Some(source));
        Self {
            cancelled,
            dialog,
            wait,
            progress,
        }
    }

    /// The worker says here how much is done, when it knows.
    pub(super) fn progress(&self) -> Arc<AtomicU32> {
        self.progress.clone()
    }

    /// The worker can stop early once this is true.
    pub(super) fn cancelled(&self) -> Arc<AtomicBool> {
        self.cancelled.clone()
    }

    /// Take the notice away. The answer says whether the person cancelled.
    pub(super) fn finish(self) -> bool {
        let cancelled = self.cancelled.load(Ordering::Acquire);
        if let Some(source) = self.wait.borrow_mut().take() {
            source.remove();
        }
        if let Some(dialog) = self.dialog.borrow_mut().take()
            && !cancelled
        {
            dialog.force_close();
        }
        cancelled
    }
}
