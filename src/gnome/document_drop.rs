//! Documents dropped on the window are opened. Pictures belong to `image_drop`.
use super::*;

/// The dropped files, when all of them are documents Leaf can open.
pub(super) fn documents(value: &glib::Value) -> Option<Vec<PathBuf>> {
    let files = value.get::<gdk::FileList>().ok()?.files();
    let paths: Option<Vec<_>> = files.iter().map(|file| file.path()).collect();
    paths.filter(|paths| {
        !paths.is_empty() && paths.iter().all(|path| wordcraft_gnome::can_open(path))
    })
}

/// Open them once the drop has finished: opening can take a while.
pub(super) fn open(host: &std::rc::Weak<Workspace>, paths: Vec<PathBuf>) {
    let host = host.clone();
    glib::idle_add_local_once(move || {
        let Some(host) = host.upgrade() else { return };
        for path in paths {
            open_path(&host, &path);
        }
    });
}

/// The canvas has its own target; this one covers the toolbars, the sidebar and the tabs.
pub(super) fn install(host: &Rc<Workspace>) {
    let target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    let weak = Rc::downgrade(host);
    target.connect_drop(move |_, value, _, _| {
        let free = weak
            .upgrade()
            .is_some_and(|host| host.window.visible_dialog().is_none());
        match documents(value).filter(|_| free) {
            Some(paths) => {
                open(&weak, paths);
                true
            }
            None => false,
        }
    });
    host.window.add_controller(target);
}
