//! The keys of a Mac for shortcuts written as in Linux: Command for most of what Control does.
//!
//! Only rules, without GTK. The rules and most of the keys come from Leaf's sister apps
//! (`keys.rs` in <https://github.com/frandavid100/posy-ui>).
use std::borrow::Cow;

/// The keys that go down with another one. What reads them expects Linux's: `control` is then
/// the key of the application's shortcuts, and `command` stays only in what is none of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    pub command: bool,
}

/// Shortcuts that are others in a Mac. The system keeps Cmd+H, Cmd+? and F11, Option types
/// characters, and it is the key to move or delete by words and paragraphs.
const OTHERS: [(&str, &str); 9] = [
    ("<Control>h", "<Shift><Meta>h"),
    ("<Control>question", "<Meta>slash"),
    ("F11", "<Control><Meta>f"),
    ("<Alt>equal", "<Control>equal"),
    ("<Alt><Shift>d", "<Control><Shift>d"),
    ("<Control>BackSpace", "<Alt>BackSpace"),
    ("<Control>Delete", "<Alt>Delete"),
    ("<Control>Up", "<Alt>Up"),
    ("<Control>Down", "<Alt>Down"),
];

/// Those that keep Control in a Mac: the tabs, and what the system does with Command (its search
/// and minimizing the window).
fn stays(key: &str, alt: bool) -> bool {
    match key {
        "Tab" | "KP_Tab" | "ISO_Left_Tab" | "space" => true,
        "Page_Up" | "KP_Page_Up" | "Page_Down" | "KP_Page_Down" => true,
        "m" | "M" => !alt,
        _ => false,
    }
}

/// A shortcut such as `<Control>s`, with the keys of a Mac.
pub fn accelerator(linux: &str) -> String {
    if let Some((_, mac)) = OTHERS.iter().find(|(other, _)| *other == linux) {
        return (*mac).into();
    }
    let key = linux.rsplit('>').next().unwrap_or(linux);
    if stays(key, linux.contains("<Alt>")) {
        linux.into()
    } else {
        linux.replace("<Control>", "<Meta>")
    }
}

/// What is held with `key` in a Mac, as Linux would say it.
pub fn portable(key: &str, held: Held) -> Held {
    let only_control = held.control && !held.command && !held.shift && !held.alt;
    if key == "equal" && only_control {
        // The equation, that Option can't have.
        return Held {
            alt: true,
            ..Held::default()
        };
    }
    let (ours, rest) = if stays(key, held.alt) {
        (held.control, held.command)
    } else {
        (held.command, held.control)
    };
    Held {
        control: ours,
        command: rest,
        ..held
    }
}

/// The same in the page, where a Mac also moves and deletes with other keys. Option goes by words
/// and paragraphs; Command, to the ends of the line and the document. Option with Shift and the
/// vertical arrows still moves the paragraph.
pub fn editing(key: &str, held: Held) -> (&str, Held) {
    let plain = key.strip_prefix("KP_").unwrap_or(key);
    let bare = Held {
        alt: false,
        command: false,
        ..held
    };
    let by_word = Held {
        control: true,
        ..bare
    };
    match (held.control, held.alt, held.command) {
        (false, true, false) => match plain {
            "Up" | "Down" if held.shift => {}
            "Left" | "Right" | "Up" | "Down" | "BackSpace" | "Delete" => return (plain, by_word),
            _ => {}
        },
        (false, false, true) => match plain {
            "Left" => return ("Home", bare),
            "Right" => return ("End", bare),
            "Up" => return ("Home", by_word),
            "Down" => return ("End", by_word),
            _ => {}
        },
        _ => {}
    }
    (key, portable(key, held))
}

/// A help text with the names of Linux's shortcuts, as «Bold (Ctrl+B)», with those of a Mac.
pub fn text(linux: &str) -> Cow<'_, str> {
    if !linux.contains("Ctrl+") {
        return linux.into();
    }
    let mut parts = linux.split("Ctrl+");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let mut accel = String::from("<Control>");
        let mut rest = part;
        for (name, modifier) in [
            ("Alt+", "<Alt>"),
            ("Shift+", "<Shift>"),
            ("Mayús+", "<Shift>"),
        ] {
            if let Some(after) = rest.strip_prefix(name) {
                accel += modifier;
                rest = after;
            }
        }
        let word = rest
            .find(|c: char| !c.is_alphanumeric())
            .filter(|&end| end > 0)
            .unwrap_or_else(|| {
                if rest.starts_with(char::is_alphanumeric) {
                    rest.len()
                } else {
                    rest.chars().next().map_or(0, char::len_utf8)
                }
            });
        let (key, after) = rest.split_at(word);
        if key.chars().count() == 1 {
            accel += &key.to_lowercase();
            out += &symbols(&accelerator(&accel));
        } else {
            // A click, for instance.
            out += "Cmd+";
            out += key;
        }
        out += after;
    }
    out.into()
}

fn symbols(accel: &str) -> String {
    let mut out = String::new();
    for (name, symbol) in [
        ("<Control>", '⌃'),
        ("<Alt>", '⌥'),
        ("<Shift>", '⇧'),
        ("<Meta>", '⌘'),
    ] {
        if accel.contains(name) {
            out.push(symbol);
        }
    }
    out + &accel.rsplit('>').next().unwrap_or(accel).to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(keys: &str) -> Held {
        Held {
            shift: keys.contains('⇧'),
            control: keys.contains('⌃'),
            alt: keys.contains('⌥'),
            command: keys.contains('⌘'),
        }
    }

    #[test]
    fn shortcuts_use_command_but_for_what_the_system_keeps() {
        for (linux, mac) in [
            ("<Control>s", "<Meta>s"),
            ("<Control><Alt>m", "<Meta><Alt>m"),
            ("<Control>m", "<Control>m"),
            ("<Control><Shift>space", "<Control><Shift>space"),
            ("<Control>h", "<Shift><Meta>h"),
            ("<Control>BackSpace", "<Alt>BackSpace"),
            ("<Alt><Shift>Up", "<Alt><Shift>Up"),
            ("F7", "F7"),
        ] {
            assert_eq!(accelerator(linux), mac);
        }
    }

    #[test]
    fn every_shortcut_shown_reaches_the_code_as_in_linux() {
        for linux in [
            "<Control>s",
            "<Control><Shift>z",
            "<Control><Alt>1",
            "<Control><Alt>m",
            "<Control>m",
            "<Control><Shift>m",
            "<Control>Return",
            "<Control>BackSpace",
            "<Control>Delete",
            "<Control>Up",
            "<Control>Down",
            "<Alt><Shift>Up",
            "<Alt>equal",
            "<Control><Shift>space",
            "<Shift>F3",
        ] {
            let read = |accel: &str| Held {
                shift: accel.contains("<Shift>"),
                control: accel.contains("<Control>"),
                alt: accel.contains("<Alt>"),
                command: accel.contains("<Meta>"),
            };
            let mac = accelerator(linux);
            let key = mac.rsplit('>').next().unwrap();
            assert_eq!(editing(key, read(&mac)), (key, read(linux)), "{linux}");
        }
    }

    #[test]
    fn the_page_moves_as_in_a_mac() {
        for (key, pressed, linux, seen) in [
            ("Left", "⌥", "Left", "⌃"),
            ("KP_Right", "⌥⇧", "Right", "⌃⇧"),
            ("Left", "⌘", "Home", ""),
            ("Down", "⌘⇧", "End", "⌃⇧"),
            ("Page_Down", "⌃", "Page_Down", "⌃"),
            ("c", "⌃", "c", "⌘"),
            ("m", "⌘", "m", "⌘"),
            ("Left", "⇧", "Left", "⇧"),
        ] {
            assert_eq!(editing(key, held(pressed)), (linux, held(seen)), "{key}");
        }
    }

    #[test]
    fn help_texts() {
        for (linux, mac) in [
            ("Rehacer (Ctrl+Mayús+Z)", "Rehacer (⇧⌘Z)"),
            ("Zoom In (Ctrl++)", "Zoom In (⌘+)"),
            ("Zoom Out (Ctrl+-)", "Zoom Out (⌘-)"),
            ("press Ctrl+Alt+M to add", "press ⌥⌘M to add"),
            (
                "Ctrl+F searches; Ctrl+H replaces.",
                "⌘F searches; ⇧⌘H replaces.",
            ),
            ("Ctrl+M", "⌃M"),
            ("Ctrl+clic para abrir", "Cmd+clic para abrir"),
            ("Bold", "Bold"),
        ] {
            assert_eq!(text(linux), mac);
        }
    }
}
