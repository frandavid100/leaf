use wordcraft_gnome::shortcut_keys::{KeyMeaning, latin_character};

const S: u32 = 39;
const W: u32 = 25;

fn meaning(layout: i32, level: i32, character: char) -> KeyMeaning {
    KeyMeaning {
        layout,
        level,
        character,
    }
}

#[test]
fn non_latin_layouts_use_the_installed_latin_layout() {
    // US + Hebrew, with Hebrew active: S types dalet and W types an apostrophe.
    let s = [
        meaning(0, 0, 's'),
        meaning(0, 1, 'S'),
        meaning(1, 0, 'ד'),
        meaning(1, 1, 'S'),
    ];
    assert_eq!(latin_character(1, &[0], &s, S, false), Some('s'));
    assert_eq!(latin_character(1, &[0], &s, S, true), Some('S'));
    let w = [meaning(0, 0, 'w'), meaning(1, 0, '\'')];
    assert_eq!(latin_character(1, &[0], &w, W, false), Some('w'));
    // The position follows the user's own Latin layout, here AZERTY.
    let a = [meaning(0, 0, 'ф'), meaning(1, 0, 'q')];
    assert_eq!(latin_character(0, &[1], &a, 38, false), Some('q'));
}

#[test]
fn latin_layouts_are_never_reinterpreted() {
    let polish = [meaning(0, 0, 'n'), meaning(0, 2, 'ń')];
    assert_eq!(latin_character(0, &[0], &polish, 57, false), None);
    let azerty = [meaning(0, 0, 's'), meaning(1, 0, 'a')];
    assert_eq!(latin_character(1, &[0, 1], &azerty, S, false), None);
}

#[cfg(not(any(windows, target_os = "macos")))]
#[test]
fn a_single_non_latin_layout_uses_us_positions() {
    let s = [meaning(0, 0, 'ד')];
    for (keycode, shift, expected) in [
        (S, false, 's'),
        (S, true, 'S'),
        (W, false, 'w'),
        (55, false, 'v'),
        (21, true, '+'),
        (61, true, '?'),
    ] {
        assert_eq!(latin_character(0, &[], &s, keycode, shift), Some(expected));
    }
    // Function, arrow and editing keys keep their own meaning.
    for keycode in [9, 22, 23, 36, 37, 50, 65, 67, 111] {
        assert_eq!(latin_character(0, &[], &s, keycode, false), None);
    }
}
