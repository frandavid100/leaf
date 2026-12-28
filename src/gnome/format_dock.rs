//! Where a formatting panel goes when it does not float over the page: at the side while
//! it is pinned, and at the bottom while the window is narrow. The panel keeps its widgets
//! and its popover; only its content moves.
use super::*;

/// Below this width a floating panel would hide most of the page.
const NARROW: i32 = 560;
/// The least width of page that a panel at the side has to leave.
const PAGE: i32 = 400;

struct Docked {
    pop: gtk::Popover,
    body: gtk::Widget,
    header: Rc<FormatHeader>,
}

thread_local! {
    /// The content of every docked popover, for the code that looks for its controls.
    static BODIES: RefCell<Vec<(glib::WeakRef<gtk::Popover>, std::rc::Weak<FormatDock>)>> =
        const { RefCell::new(Vec::new()) };
}

fn dock_of(pop: &gtk::Popover) -> Option<Rc<FormatDock>> {
    BODIES.with(|bodies| {
        bodies.borrow().iter().find_map(|(weak, dock)| {
            (weak.upgrade().as_ref() == Some(pop)).then(|| dock.upgrade())?
        })
    })
}

fn docked_body(pop: &gtk::Popover) -> Option<gtk::Widget> {
    let dock = dock_of(pop)?;
    let docked = dock.docked.borrow();
    docked.as_ref().map(|docked| docked.body.clone())
}
/// The content of a panel, wherever it is.
pub(super) fn body(pop: &gtk::Popover) -> Option<gtk::Widget> {
    pop.child().or_else(|| docked_body(pop))
}
pub(super) fn docked(pop: &gtk::Popover) -> bool {
    dock_of(pop).is_some()
}
/// Whether the person can see the panel, floating or docked.
pub(super) fn shown(pop: &gtk::Popover) -> bool {
    pop.is_visible() || docked_body(pop).is_some_and(|body| body.is_mapped())
}
/// Whether the keyboard focus is in a panel.
pub(super) fn has_focus(ui: &Ui, pop: &gtk::Popover) -> bool {
    ui.host
        .upgrade()
        .and_then(|host| gtk::prelude::GtkWindowExt::focus(&host.window))
        .is_some_and(|focus| {
            focus.is_ancestor(pop)
                || docked_body(pop).is_some_and(|body| focus == body || focus.is_ancestor(&body))
        })
}

pub(super) struct FormatDock {
    group: std::rc::Weak<FormatPopoverGroup>,
    canvas: glib::WeakRef<DocumentCanvas>,
    side: gtk::Box,
    sheet: gtk::Box,
    width: Cell<i32>,
    docked: RefCell<Option<Docked>>,
}

fn holder(name: &str, orientation: gtk::Orientation) -> gtk::Box {
    let holder = gtk::Box::new(orientation, 0);
    holder.set_widget_name(name);
    holder.append(&gtk::Separator::new(
        if orientation == gtk::Orientation::Horizontal {
            gtk::Orientation::Vertical
        } else {
            gtk::Orientation::Horizontal
        },
    ));
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_propagate_natural_height(true);
    // The same rules of the floating panels apply to their controls.
    scroll.add_css_class("format-popover");
    scroll.add_css_class("style-popover");
    holder.append(&scroll);
    holder.set_visible(false);
    holder
}
fn scroll(holder: &gtk::Box) -> gtk::ScrolledWindow {
    holder.last_child().and_downcast().unwrap()
}

impl FormatDock {
    /// The document with its two places for a panel.
    pub(super) fn install(
        group: &Rc<FormatPopoverGroup>,
        content: &impl IsA<gtk::Widget>,
        canvas: &DocumentCanvas,
    ) -> gtk::Box {
        let side = holder("format-side", gtk::Orientation::Horizontal);
        let sheet = holder("format-sheet", gtk::Orientation::Vertical);
        // The page takes the space that is left, not the panel.
        side.set_hexpand(false);
        side.set_size_request(320, -1);
        scroll(&side).set_vexpand(true);
        scroll(&sheet).set_hexpand(true);
        scroll(&sheet).set_max_content_height(300);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        content.set_hexpand(true);
        row.append(content);
        row.append(&side);
        row.set_vexpand(true);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.append(&row);
        column.append(&sheet);
        let dock = Rc::new(Self {
            group: Rc::downgrade(group),
            canvas: canvas.downgrade(),
            side,
            sheet,
            width: Cell::new(900),
            docked: RefCell::new(None),
        });
        for holder in [&dock.side, &dock.sheet] {
            let keys = gtk::EventControllerKey::new();
            let weak = Rc::downgrade(&dock);
            keys.connect_key_pressed(move |_, key, _, _| {
                let Some(dock) = weak.upgrade().filter(|_| key == gdk::Key::Escape) else {
                    return glib::Propagation::Proceed;
                };
                let back = dock
                    .docked
                    .borrow()
                    .as_ref()
                    .and_then(|docked| docked.header.back.borrow().clone());
                match back {
                    Some(back) => back(),
                    None => dock.close(),
                }
                glib::Propagation::Stop
            });
            holder.add_controller(keys);
        }
        group.dock.replace(Some(dock));
        column
    }

    /// Whether the panels go here instead of floating.
    pub(super) fn wanted(&self) -> bool {
        self.width.get() < NARROW || self.group.upgrade().is_some_and(|group| group.pinned.get())
    }

    pub(super) fn width(&self, width: i32) {
        if self.width.replace(width) == width {
            return;
        }
        if !self.wanted() {
            self.release();
        } else if let Some(docked) = self.docked.borrow().as_ref() {
            self.place(&docked.body);
        }
    }

    fn place(&self, body: &gtk::Widget) {
        let width = self.width.get();
        let panel = body.measure(gtk::Orientation::Horizontal, -1).1;
        let (here, other) = if width < NARROW || width - panel < PAGE {
            (&self.sheet, &self.side)
        } else {
            (&self.side, &self.sheet)
        };
        if here.is_visible()
            && scroll(here)
                .child()
                .is_some_and(|child| body.is_ancestor(&child) || child == *body)
        {
            return;
        }
        scroll(other).set_child(None::<&gtk::Widget>);
        other.set_visible(false);
        scroll(here).set_child(Some(body));
        here.set_visible(true);
    }

    /// Take the content of a popover that has just opened, and close the popover.
    pub(super) fn dock(self: &Rc<Self>, pop: &gtk::Popover, header: &Rc<FormatHeader>) {
        let same = self
            .docked
            .borrow()
            .as_ref()
            .is_some_and(|docked| docked.pop == *pop);
        if same {
            pop.popdown();
            return;
        }
        self.release();
        let Some(body) = pop.child() else { return };
        BODIES.with(|bodies| {
            let mut bodies = bodies.borrow_mut();
            bodies.retain(|(pop, _)| pop.upgrade().is_some());
            bodies.push((pop.downgrade(), Rc::downgrade(self)));
        });
        pop.set_visible(false);
        pop.set_child(None::<&gtk::Widget>);
        header.set_docked(true);
        self.docked.replace(Some(Docked {
            pop: pop.clone(),
            body: body.clone(),
            header: header.clone(),
        }));
        self.place(&body);
        body.child_focus(gtk::DirectionType::TabForward);
    }

    /// Give the content back to its popover.
    pub(super) fn release(&self) {
        let Some(docked) = self.docked.take() else {
            return;
        };
        for holder in [&self.side, &self.sheet] {
            holder.set_visible(false);
            scroll(holder).set_child(None::<&gtk::Widget>);
        }
        BODIES.with(|bodies| {
            bodies
                .borrow_mut()
                .retain(|(pop, _)| pop.upgrade().is_some_and(|pop| pop != docked.pop))
        });
        docked.header.set_docked(false);
        docked.pop.set_child(Some(&docked.body));
        // What a panel does when it closes: go back to its first page and return what
        // it borrowed.
        docked.pop.emit_by_name::<()>("closed", &[]);
    }

    /// The close button: the panel goes away and the next one floats again.
    pub(super) fn close(&self) {
        self.release();
        if let Some(group) = self.group.upgrade() {
            group.pin(false);
        }
        if let Some(canvas) = self.canvas.upgrade() {
            canvas.grab_focus();
        }
    }
}

/// Close a panel after its choice was made, wherever it is.
pub(super) fn dismiss(pop: &gtk::Popover) {
    match dock_of(pop) {
        Some(dock) => dock.release(),
        None => pop.popdown(),
    }
}
