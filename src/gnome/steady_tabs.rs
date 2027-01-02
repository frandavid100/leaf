//! Dragging tabs without closing the program. libadwaita (1.5 to 1.10, at least) closes it when,
//! during a drag, another tab opens or closes or the bar stops being seen, when a tab closes while
//! another is still being placed, and when a tab is pulled out in one move and is looked for in a
//! place that is no longer there. This lets go in time, and starts no other drag until everything
//! has settled. Clicks always work. It is Posy's `tabs`, kept the same to compare them.
use super::*;

/// How long a tab takes to open or close, with a margin.
const CHANGE: std::time::Duration = std::time::Duration::from_millis(600);

thread_local! {
    static BARS: RefCell<Vec<glib::WeakRef<adw::TabBar>>> = const { RefCell::new(Vec::new()) };
}

/// Look after a bar while it exists. Once, when it is created.
pub(super) fn watch(bar: &adw::TabBar) {
    BARS.with_borrow_mut(|bars| {
        bars.retain(|bar| bar.upgrade().is_some());
        bars.push(bar.downgrade());
    });
    // The last change that has not settled yet. No drag starts meanwhile.
    let change = Rc::new(Cell::new(None::<u64>));
    let busy = change.clone();
    let press = gtk::GestureClick::new();
    // Any button, and touch too.
    press.set_button(0);
    press.set_propagation_phase(gtk::PropagationPhase::Capture);
    press.connect_pressed(move |press, _, x, y| {
        if let Some(bar) = press.widget().and_downcast::<adw::TabBar>() {
            allow(&bar, busy.get().is_none() && on_selected(&bar, x, y));
        }
    });
    bar.add_controller(press);

    type Connected = (adw::TabView, [glib::SignalHandlerId; 2]);
    let connected: RefCell<Option<Connected>> = RefCell::default();
    let count = Rc::new(Cell::new(0));
    let changed = move |bar: &adw::TabBar| {
        count.set(count.get() + 1);
        change.set(Some(count.get()));
        when_settled(bar, &change, count.get());
    };
    let follow = move |bar: &adw::TabBar| {
        if let Some((view, ids)) = connected.take() {
            ids.into_iter().for_each(|id| view.disconnect(id));
        }
        let Some(view) = bar.view() else { return };
        changed(bar);
        let ids = ["page-attached", "page-detached"].map(|signal| {
            let changed = changed.clone();
            view.connect_closure(
                signal,
                false,
                glib::closure_local!(
                    #[watch]
                    bar,
                    move |view: adw::TabView, _: adw::TabPage, _: i32| {
                        // Unless the drag itself is what moves it.
                        if !view.is_transferring_page() {
                            hold(bar);
                        }
                        changed(bar);
                    }
                ),
            )
        });
        connected.replace(Some((view, ids)));
    };
    follow(bar);
    bar.connect_view_notify(follow);
}

/// Whether the tab is still in this window: it may leave while its changes are asked about.
pub(super) fn is_here(view: &adw::TabView, page: &adw::TabPage) -> bool {
    place(view, page).is_some()
}

/// Before closing a tab, let go of the one that is dragged and finish placing the last one.
pub(super) fn prepare_close(view: &adw::TabView, page: &adw::TabPage) {
    let bars = BARS.with_borrow(|bars| {
        bars.iter()
            .filter_map(glib::WeakRef::upgrade)
            .collect::<Vec<_>>()
    });
    for bar in bars.iter().filter(|bar| bar.view().as_ref() == Some(view)) {
        hold(bar);
    }
    // Letting go may have moved it. If its neighbour is still being placed after a drag, the bar
    // would use memory that is already freed.
    if let Some(at) = place(view, page) {
        in_its_place(view, at);
    }
}

fn place(view: &adw::TabView, page: &adw::TabPage) -> Option<i32> {
    (0..view.n_pages()).find(|at| view.nth_page(*at) == *page)
}

/// Let go of what is dragged.
fn hold(bar: &adw::TabBar) {
    each_drag(bar.upcast_ref(), &|drag| drag.reset());
    allow(bar, false);
}

/// After the change, forget the last place and allow dragging again. Not on a press: until the
/// next frame, the bar would not know which tab was pressed.
fn when_settled(bar: &adw::TabBar, change: &Rc<Cell<Option<u64>>>, this: u64) {
    let (bar, change) = (bar.downgrade(), change.clone());
    glib::timeout_add_local(CHANGE, move || {
        let Some(bar) = bar.upgrade().filter(|_| change.get() == Some(this)) else {
            return glib::ControlFlow::Break;
        };
        // One pulled out is in the air; dropping it brings another change.
        if bar.view().is_some_and(|view| view.is_transferring_page()) {
            return glib::ControlFlow::Continue;
        }
        forget_place(&bar);
        change.set(None);
        glib::ControlFlow::Break
    });
}

fn allow(bar: &adw::TabBar, yes: bool) {
    let phase = if yes {
        gtk::PropagationPhase::Bubble
    } else {
        gtk::PropagationPhase::None
    };
    each_drag(bar.upcast_ref(), &|drag| drag.set_propagation_phase(phase));
}

/// Whether that point is in the tab in view. Each tab has its own bar inside, so dragging another
/// one would show that one's bar and hide this one halfway.
fn on_selected(bar: &adw::TabBar, x: f64, y: f64) -> bool {
    let mut at = bar.pick(x, y, gtk::PickFlags::DEFAULT);
    while let Some(widget) = at.filter(|widget| widget != bar) {
        if widget.css_name() == "tab" {
            return widget.state_flags().contains(gtk::StateFlags::SELECTED);
        }
        at = widget.parent();
    }
    false
}

/// The bar remembers where the last dragged tab ended and, if the next one is pulled out in one
/// move, looks for a tab there even if there are fewer now. Better with a tab that is not in view,
/// because the bar would scroll to that one.
fn forget_place(bar: &adw::TabBar) {
    let Some(view) = bar.view() else { return };
    let chosen = view.selected_page();
    let mut free = view.n_pinned_pages()..view.n_pages();
    let first = free.start;
    let other = free.find(|at| Some(view.nth_page(*at)) != chosen);
    if let Some(at) = other.or((first < view.n_pages()).then_some(first)) {
        in_its_place(&view, at);
    }
}

/// Tell the bar that a tab is where it is. Nothing moves, but it finishes what it had halfway.
fn in_its_place(view: &adw::TabView, at: i32) {
    view.emit_by_name::<()>("page-reordered", &[&view.nth_page(at), &at]);
}

/// The gestures that the bar has for dragging: one for pinned tabs and one for the rest.
fn each_drag(widget: &gtk::Widget, act: &impl Fn(&gtk::GestureDrag)) {
    if widget.type_().name() == "AdwTabBox" {
        let all = widget.observe_controllers();
        for drag in all.iter::<glib::Object>().flatten() {
            if let Ok(drag) = drag.downcast::<gtk::GestureDrag>() {
                act(&drag);
            }
        }
        return;
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        each_drag(&widget, act);
        child = widget.next_sibling();
    }
}
