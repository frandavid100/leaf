//! The name of a part above the thumbnails of its pages, as wide as one of them: it starts where
//! they do and, if it has no room, it is cut and read whole in its tooltip. Posy's `SectionName`
//! (`section.rs` in <https://github.com/frandavid100/posy-ui>, 9b1f211), which Petal uses too:
//! change it there first. Its two lines of CSS are in appearance.rs.
use super::*;

/// What the button sticks out of the thumbnail on each side. Only seen under the pointer.
pub(super) const PADDING: i32 = 8;

pub(super) struct SectionName {
    /// Centred with the thumbnails, or `PADDING` pixels before they start.
    pub(super) root: adw::Clamp,
    /// To give it the focus or open its menu.
    pub(super) button: gtk::MenuButton,
}

impl SectionName {
    /// `spoken` is what the screen reader says and `width`, that of its thumbnails. `menu` is called
    /// each time it opens, so making many names costs little.
    pub(super) fn new(
        name: &str,
        spoken: &str,
        width: i32,
        menu: impl Fn(&gtk::MenuButton) -> gio::Menu + 'static,
    ) -> Self {
        let label = gtk::Label::builder()
            .label(name)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .xalign(0.0)
            .build();
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        content.append(&label);
        content.append(&gtk::Image::from_icon_name("pan-down-symbolic"));
        let button = gtk::MenuButton::builder()
            .child(&content)
            .css_classes(["flat", "section-name"])
            .halign(gtk::Align::Start)
            .has_tooltip(true)
            .build();
        button.update_property(&[gtk::accessible::Property::Label(spoken)]);
        // The tooltip, only if it is cut and without the menu over it.
        button.connect_query_tooltip(move |button, _, _, _, tip| {
            let cut = label.layout().is_ellipsized() && !button.is_active();
            tip.set_text(cut.then(|| label.text()).as_deref());
            cut
        });
        button.set_create_popup_func(move |button| {
            button.set_menu_model(Some(&menu(button)));
            if let Some(popover) = button.popover().and_downcast::<gtk::Popover>() {
                popover.set_halign(gtk::Align::Start);
                popover.set_has_arrow(false);
            }
        });
        // In pixels, as the thumbnails: it doesn't grow with the size of the text.
        let root = adw::Clamp::builder()
            .unit(adw::LengthUnit::Px)
            .child(&button)
            .build();
        root.set_maximum_size(width + 2 * PADDING);
        root.set_tightening_threshold(width + 2 * PADDING);
        Self { root, button }
    }
}
