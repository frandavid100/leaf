//! The keys of each system: Control in Linux and Windows, Command in a Mac. The rules are in
//! `wordcraft_gnome::mac_keys`; outside a Mac everything here returns what it gets.
use super::*;
use std::borrow::Cow;
use wordcraft_gnome::mac_keys::{self, Held};

const MAC: bool = cfg!(target_os = "macos");

/// The key held with a click or the wheel.
pub(super) const COMMAND: gdk::ModifierType = if MAC {
    gdk::ModifierType::META_MASK
} else {
    gdk::ModifierType::CONTROL_MASK
};

/// A shortcut written as in Linux, such as `<Control>s`.
pub(super) fn accel(linux: &str) -> Cow<'_, str> {
    if MAC {
        mac_keys::accelerator(linux).into()
    } else {
        linux.into()
    }
}

/// A help text that names shortcuts, such as «Bold (Ctrl+B)».
pub(super) fn text(linux: &str) -> Cow<'_, str> {
    if MAC {
        mac_keys::text(linux)
    } else {
        linux.into()
    }
}

/// The modifiers of a key press, as Linux would give them.
pub(super) fn state(key: gdk::Key, state: gdk::ModifierType) -> gdk::ModifierType {
    if !MAC {
        return state;
    }
    let name = key.name().unwrap_or_default();
    with(state, mac_keys::portable(&name, held(state)))
}

/// The same in the page, where some keys change too.
pub(super) fn editing(key: gdk::Key, state: gdk::ModifierType) -> (gdk::Key, gdk::ModifierType) {
    if !MAC {
        return (key, state);
    }
    let name = key.name().unwrap_or_default();
    let (new, seen) = mac_keys::editing(&name, held(state));
    let key = if new == name.as_str() {
        key
    } else {
        gdk::Key::from_name(new).unwrap_or(key)
    };
    (key, with(state, seen))
}

/// In a Mac the tabs take Command with a number, which here is the line spacing.
pub(super) fn free_digits(tabs: &adw::TabView) {
    if MAC {
        tabs.remove_shortcuts(adw::TabViewShortcuts::ALT_DIGITS | adw::TabViewShortcuts::ALT_ZERO);
    }
}

fn held(state: gdk::ModifierType) -> Held {
    Held {
        shift: state.contains(gdk::ModifierType::SHIFT_MASK),
        control: state.contains(gdk::ModifierType::CONTROL_MASK),
        alt: state.contains(gdk::ModifierType::ALT_MASK),
        command: state.contains(gdk::ModifierType::META_MASK),
    }
}

fn with(mut state: gdk::ModifierType, held: Held) -> gdk::ModifierType {
    state.set(gdk::ModifierType::SHIFT_MASK, held.shift);
    state.set(gdk::ModifierType::CONTROL_MASK, held.control);
    state.set(gdk::ModifierType::ALT_MASK, held.alt);
    state.set(gdk::ModifierType::META_MASK, held.command);
    state
}
