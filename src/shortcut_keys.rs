//! Resolve shortcuts by physical key when the active layout has no Latin letters.

/// One meaning of the pressed key in the installed keyboard layouts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyMeaning {
    pub layout: i32,
    pub level: i32,
    pub character: char,
}

/// The Latin character a shortcut should see for the pressed key, or `None` to
/// keep the original one. `latin_layouts` are the installed layouts that type
/// Latin letters. A Latin layout in use is never reinterpreted, so AZERTY,
/// Dvorak and AltGr characters keep their own shortcuts.
pub fn latin_character(
    active_layout: i32,
    latin_layouts: &[i32],
    meanings: &[KeyMeaning],
    keycode: u32,
    shift: bool,
) -> Option<char> {
    if latin_layouts.contains(&active_layout) {
        return None;
    }
    let level = i32::from(shift);
    if let Some(&layout) = latin_layouts.iter().min() {
        return meanings
            .iter()
            .find(|m| m.layout == layout && m.level == level && m.character.is_ascii_graphic())
            .map(|m| m.character);
    }
    us_character(keycode, shift)
}

/// US positions for Linux keycodes (evdev + 8, on both X11 and Wayland), used
/// when the system only announces the non-Latin layout.
#[cfg(not(any(windows, target_os = "macos")))]
fn us_character(keycode: u32, shift: bool) -> Option<char> {
    const ROWS: [(u32, &str, &str); 4] = [
        (10, "1234567890-=", "!@#$%^&*()_+"),
        (24, "qwertyuiop[]", "QWERTYUIOP{}"),
        (38, "asdfghjkl;'`", "ASDFGHJKL:\"~"),
        (51, "\\zxcvbnm,./", "|ZXCVBNM<>?"),
    ];
    ROWS.iter().find_map(|&(first, plain, shifted)| {
        let index = keycode.checked_sub(first)? as usize;
        (if shift { shifted } else { plain }).chars().nth(index)
    })
}
#[cfg(any(windows, target_os = "macos"))]
fn us_character(_: u32, _: bool) -> Option<char> {
    None
}
