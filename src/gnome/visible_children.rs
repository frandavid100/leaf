use super::*;
use gtk::subclass::prelude::*;

/// Room around the visible part, for the shadows of what is just outside it.
const MARGIN: f32 = 64.0;

/// Draw the children of `parent` that its viewport shows. GTK gives the renderer everything in
/// a viewport, and Cairo goes through all of it for each frame: the shadows and borders of every
/// page of a long document took longer than the letter typed.
pub(super) fn snapshot_visible(parent: &gtk::Widget, snapshot: &gtk::Snapshot) {
    let shown = parent
        .ancestor(gtk::Viewport::static_type())
        .map(|viewport| {
            let (w, h) = (viewport.width() as f32, viewport.height() as f32);
            let room =
                gtk::graphene::Rect::new(-MARGIN, -MARGIN, w + 2.0 * MARGIN, h + 2.0 * MARGIN);
            (viewport, room)
        });
    let mut next = parent.first_child();
    while let Some(child) = next {
        let outside = shown.as_ref().is_some_and(|(viewport, room)| {
            child
                .compute_bounds(viewport)
                .is_some_and(|bounds| bounds.intersection(room).is_none())
        });
        if !outside {
            parent.snapshot_child(&child, snapshot);
        }
        next = child.next_sibling();
    }
}

/// Draw `widget` again whenever `scroll` shows another part of it.
pub(super) fn follow_scroll(widget: &impl IsA<gtk::Widget>, scroll: &gtk::ScrolledWindow) {
    for adjustment in [scroll.hadjustment(), scroll.vadjustment()] {
        let weak = widget.as_ref().downgrade();
        let draw = move || {
            if let Some(widget) = weak.upgrade() {
                widget.queue_draw();
            }
        };
        adjustment.connect_page_size_notify(glib::clone!(
            #[strong]
            draw,
            move |_| draw()
        ));
        adjustment.connect_value_changed(move |_| draw());
    }
}

mod imp {
    use super::*;
    #[derive(Default)]
    pub struct VisibleBox;
    #[glib::object_subclass]
    impl ObjectSubclass for VisibleBox {
        const NAME: &'static str = "LeafVisibleBox";
        type Type = super::VisibleBox;
        type ParentType = gtk::Box;
    }
    impl ObjectImpl for VisibleBox {}
    impl WidgetImpl for VisibleBox {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            snapshot_visible(self.obj().upcast_ref(), snapshot);
        }
        /// The list is one stop for Tab, at the child marked as the current one; the arrows go
        /// through it. Otherwise a long document has a stop for every page.
        fn focus(&self, direction: gtk::DirectionType) -> bool {
            let list = self.obj();
            let Some(inside) = list.focus_child() else {
                let mut child = list.first_child();
                while let Some(w) = child {
                    if w.has_css_class("selected-thumb") {
                        return w.child_focus(direction);
                    }
                    child = w.next_sibling();
                }
                return self.parent_focus(direction);
            };
            let next = match direction {
                gtk::DirectionType::Up => inside.prev_sibling(),
                gtk::DirectionType::Down => inside.next_sibling(),
                _ => return false,
            };
            // At either end the focus stays where it is.
            next.is_none_or(|w| w.child_focus(direction))
        }
    }
    impl BoxImpl for VisibleBox {}
}
glib::wrapper! {
    /// A box in a viewport that only draws the children in view.
    pub struct VisibleBox(ObjectSubclass<imp::VisibleBox>)
    @extends gtk::Box, gtk::Widget,
    @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}
impl VisibleBox {
    pub(super) fn vertical() -> gtk::Box {
        glib::Object::builder::<Self>()
            .property("orientation", gtk::Orientation::Vertical)
            .build()
            .upcast()
    }
}
