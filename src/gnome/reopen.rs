//! Reopen closed tabs, and return to the place where a document was left.
use super::*;

const LIMIT: usize = 20;

thread_local! {
    static CLOSED: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// A document with a file is about to be released.
pub(super) fn closing(ui: &Ui) {
    let Some(path) = document_path(ui) else {
        return;
    };
    if let Some(doc) = ui.current.borrow().as_ref() {
        wordcraft_gnome::places::remember(&doc.session, &path);
    }
    CLOSED.with(|closed| {
        let mut closed = closed.borrow_mut();
        closed.retain(|other| *other != path);
        closed.push(path);
        if closed.len() > LIMIT {
            closed.remove(0);
        }
    });
}

fn reopen(host: &Rc<Workspace>) {
    let path = CLOSED.with(|closed| {
        let mut closed = closed.borrow_mut();
        while let Some(path) = closed.pop() {
            if path.is_file() {
                return Some(path);
            }
        }
        None
    });
    match (path, selected_ui(host)) {
        (Some(path), _) => open_path(host, &path),
        (None, Some(ui)) => ui
            .toasts
            .add_toast(toast(wordcraft_gnome::t!("No Closed Tabs to Reopen"))),
        _ => {}
    }
}

/// The tab shows this file from now on.
pub(super) fn shows_file(ui: &Rc<Ui>, path: &Path) {
    matches_disk(ui, path);
    recent::remember(path);
    if let Some(doc) = ui.current.borrow_mut().as_mut() {
        recent_previews::keep(&mut doc.session, path);
    }
    // Plain text keeps no path in the engine, which would let it be overwritten.
    ui.source_path.replace(Some(path.to_path_buf()));
    sync_tab(ui);
    losses::check(ui, path);
    notices::check_writable(ui, path);
    view_modes::restore(ui);
    let restored = ui
        .current
        .borrow_mut()
        .as_mut()
        .is_some_and(|doc| wordcraft_gnome::places::restore(&mut doc.session, path));
    if restored {
        refresh_selection(ui);
        reveal_place(ui);
    }
}

/// A new window or tab settles its size and zoom in its first frames, so follow the
/// caret until its position is stable. Any other movement ends this.
pub(super) fn reveal_place(ui: &Rc<Ui>) {
    let weak = Rc::downgrade(ui);
    let generation = ui.caret_navigation_generation.get();
    let (last, stable, frames) = (Cell::new(None), Cell::new(0), Cell::new(0));
    ui.scroll.add_tick_callback(move |scroll, _| {
        let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
            return glib::ControlFlow::Break;
        };
        frames.set(frames.get() + 1);
        if ui.caret_navigation_generation.get() != generation || frames.get() > 120 {
            return glib::ControlFlow::Break;
        }
        let adjustment = scroll.vadjustment();
        let Some(y) = caret_y(&ui).filter(|_| adjustment.page_size() > 0.0) else {
            return glib::ControlFlow::Continue;
        };
        if last.replace(Some(y)) == Some(y) {
            stable.set(stable.get() + 1);
        } else {
            stable.set(0);
            let end = (adjustment.upper() - adjustment.page_size()).max(0.0);
            adjustment.set_value((y - adjustment.page_size() / 3.0).clamp(0.0, end));
            refresh_pages(&ui);
        }
        if stable.get() > 5 {
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}

pub(super) fn install(host: &Rc<Workspace>) {
    window_action(host, "reopen-tab", reopen);
}
