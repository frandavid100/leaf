//! Keeps the icons that are on screen alive.
//!
//! GTK loads each icon in a thread and remembers only the last hundred it was asked for.
//! When a window with many icons appears, one can leave that list while its thread still
//! works. The thread then frees it, and if GTK asks for the same icon at that moment it
//! takes an object that is being destroyed and Leaf closes (issue 413; gtkicontheme.c,
//! `icon_cache_lookup`, the same in GTK's main branch on 2027-01-01). An icon with a
//! reference held here is never freed by a thread.
use super::*;
use std::collections::HashMap;

/// The arrows of menus and lists, which the style draws and no image shows.
const ARROWS: [&str; 4] = [
    "pan-down-symbolic",
    "pan-up-symbolic",
    "pan-end-symbolic",
    "pan-start-symbolic",
];

/// Name, size, scale and direction, which is none in the arrows of the style.
type Key = (glib::GString, i32, i32, gtk::TextDirection);

thread_local! {
    static KEPT: RefCell<HashMap<Key, gtk::IconPaintable>> = RefCell::default();
}

/// GTK forgets its icons when their theme or folders change, also once while Leaf starts.
pub(super) fn install(theme: &gtk::IconTheme) {
    theme.connect_changed(|theme| {
        KEPT.with_borrow_mut(|kept| {
            for (key, icon) in kept.iter_mut() {
                *icon = look_up(theme, key);
            }
        });
    });
}

fn look_up(theme: &gtk::IconTheme, (name, size, scale, direction): &Key) -> gtk::IconPaintable {
    if *direction == gtk::TextDirection::None {
        let flags = gtk::IconLookupFlags::empty();
        return theme.lookup_icon(name, &[], *size, *scale, *direction, flags);
    }
    // As GTK's own images do: it remembers apart the icons asked with other names (a themed
    // icon adds the full colour one) or without PRELOAD.
    theme.lookup_by_gicon(
        &gio::ThemedIcon::new(name),
        *size,
        *scale,
        *direction,
        gtk::IconLookupFlags::PRELOAD,
    )
}

/// Hold the icons of the visible images under `root`. Call it before `root` is shown,
/// with the scale of the window where it will be.
pub(super) fn keep(root: &impl IsA<gtk::Widget>, scale: i32) {
    let root = root.as_ref();
    let theme = gtk::IconTheme::for_display(&root.display());
    KEPT.with_borrow_mut(|kept| {
        for name in ARROWS {
            kept.entry((name.into(), 16, scale, gtk::TextDirection::None))
                .or_insert_with_key(|key| look_up(&theme, key));
        }
        visit(root, scale, &theme, kept);
    });
}

fn visit(
    widget: &gtk::Widget,
    scale: i32,
    theme: &gtk::IconTheme,
    kept: &mut HashMap<Key, gtk::IconPaintable>,
) {
    if let Some(image) = widget.downcast_ref::<gtk::Image>()
        && let Some(name) = image.icon_name()
    {
        let size = match (image.pixel_size(), image.icon_size()) {
            (size, _) if size > 0 => size,
            (_, gtk::IconSize::Large) => 32,
            _ => 16,
        };
        kept.entry((name, size, scale, image.direction()))
            .or_insert_with_key(|key| look_up(theme, key));
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        if widget.get_visible() {
            visit(&widget, scale, theme, kept);
        }
        child = widget.next_sibling();
    }
}
