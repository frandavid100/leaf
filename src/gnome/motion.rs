//! Whether Leaf's own animations may move things.
use super::*;

/// GNOME 50's "Reduce motion" doesn't turn off all the animations, as the older setting does, so
/// both count. GTK has the new one since 4.22: it is looked up by name because Leaf also runs on
/// older versions.
pub(super) fn animates(widget: &impl IsA<gtk::Widget>) -> bool {
    let settings = widget.settings();
    settings.is_gtk_enable_animations() && !reduced(&settings)
}

const REDUCED: &str = "gtk-interface-reduced-motion";

fn reduced(settings: &gtk::Settings) -> bool {
    settings.find_property(REDUCED).is_some()
        && glib::EnumValue::from_value(&settings.property_value(REDUCED))
            .is_some_and(|(_, value)| value.nick() == "reduce")
}

/// For the checks. False if this GTK lacks the setting.
pub(super) fn set_reduced(settings: &gtk::Settings, reduce: bool) -> bool {
    settings.find_property(REDUCED).is_some_and(|property| {
        let value = glib::EnumClass::with_type(property.value_type()).and_then(|class| {
            class.to_value_by_nick(if reduce { "reduce" } else { "no-preference" })
        });
        value.is_some_and(|value| {
            settings.set_property_from_value(REDUCED, &value);
            true
        })
    })
}
