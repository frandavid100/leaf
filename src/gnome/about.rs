//! The About dialog and the keyboard shortcuts.
use super::*;

const NEWS: &str = include_str!("../../data/releases/news.json");

/// What this version brings, as the About dialog wants it.
fn release_notes() -> Option<String> {
    let news: serde_json::Value = serde_json::from_str(NEWS).ok()?;
    let release = news["releases"]
        .as_array()?
        .iter()
        .find(|release| release["version"] == APP_VERSION)?;
    let spanish = glib::language_names()
        .iter()
        .find(|name| name.as_str() != "C")
        .map(|name| name.to_string())
        .or_else(wordcraft_gnome::regional_defaults::language)
        .is_some_and(|name| name.starts_with("es"));
    let prose = &release[if spanish { "es" } else { "en" }];
    let mut notes = format!(
        "<p>{}</p><ul>",
        glib::markup_escape_text(prose["title"].as_str()?)
    );
    for text in prose["highlights"].as_array()? {
        notes += &format!("<li>{}</li>", glib::markup_escape_text(text.as_str()?));
    }
    notes += "</ul>";
    Some(notes)
}

/// What a report needs to know about the computer. Nothing here identifies a person or a
/// document.
fn debug_info() -> String {
    let system = |path: &str, key: &str| {
        std::fs::read_to_string(path).ok().and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix(key))
                .map(|value| value.trim_matches('"').to_owned())
        })
    };
    let variable = |name: &str| std::env::var(name).unwrap_or_else(|_| "-".into());
    let package = system("/.flatpak-info", "runtime=")
        .map(|runtime| format!("Flatpak, {}", runtime.trim_start_matches("runtime/")))
        .or_else(|| std::env::var_os("APPIMAGE").map(|_| "AppImage".to_owned()))
        .unwrap_or_else(|| "native".into());
    [
        ("Leaf", APP_VERSION.to_owned()),
        ("Package", package),
        (
            "System",
            system("/etc/os-release", "PRETTY_NAME=").unwrap_or_else(|| "-".into()),
        ),
        (
            "GTK",
            format!(
                "{}.{}.{}",
                gtk::major_version(),
                gtk::minor_version(),
                gtk::micro_version()
            ),
        ),
        (
            "libadwaita",
            format!(
                "{}.{}.{}",
                adw::major_version(),
                adw::minor_version(),
                adw::micro_version()
            ),
        ),
        ("Desktop", variable("XDG_CURRENT_DESKTOP")),
        ("Session", variable("XDG_SESSION_TYPE")),
        ("Language", variable("LANG")),
    ]
    .map(|(name, value)| format!("{name}: {value}\n"))
    .concat()
}

pub(super) fn show(parent: &ApplicationWindow) {
    let w = adw::AboutDialog::new();
    w.set_application_name("Leaf");
    w.set_application_icon(app_id());
    w.set_version(APP_VERSION);
    w.set_developer_name("David Prieto");
    w.set_license_type(gtk::License::Gpl30);
    let language_licenses = wordcraft_engine::proof::packs::licence_texts()
        .into_iter()
        .map(|(title, text)| format!("{title}\n\n{text}"))
        .collect::<Vec<_>>()
        .join("\n\n");
    w.add_legal_section(
        wordcraft_gnome::t!("Language Data"),
        None,
        gtk::License::Custom,
        Some(&glib::markup_escape_text(&language_licenses)),
    );
    w.set_website("https://github.com/frandavid100/leaf");
    w.set_issue_url("https://github.com/frandavid100/leaf/issues");
    w.set_comments(wordcraft_gnome::t!(
        "Document editor for GNOME powered by WordCraft."
    ));
    if let Some(notes) = release_notes() {
        w.set_release_notes_version(APP_VERSION);
        w.set_release_notes(&notes);
    }
    w.set_debug_info(&debug_info());
    w.set_debug_info_filename("leaf-debug-info.txt");
    w.add_link(
        wordcraft_gnome::t!("Help Translate Leaf"),
        "https://github.com/frandavid100/leaf/blob/main/docs/TRANSLATING.md",
    );
    w.present(Some(parent));
}

type Group = (&'static str, Vec<(&'static str, &'static str)>);

/// GNOME's own window of shortcuts, with its search: the dialog of libadwaita 1.8 and, in
/// older systems, the window of GTK.
pub(super) fn present_shortcuts(parent: &ApplicationWindow, groups: &[Group]) {
    let escape = |text: &str| glib::markup_escape_text(text).to_string();
    let modern = adw::minor_version() >= 8;
    let mut body = String::new();
    for (title, shortcuts) in groups {
        let (group, item) = if modern {
            ("AdwShortcutsSection", "AdwShortcutsItem")
        } else {
            ("GtkShortcutsGroup", "GtkShortcutsShortcut")
        };
        body += &format!(
            "<child><object class=\"{group}\"><property name=\"title\">{}</property>",
            escape(title)
        );
        for (title, keys) in shortcuts {
            body += &format!(
                "<child><object class=\"{item}\"><property name=\"title\">{}</property>\
                 <property name=\"accelerator\">{}</property></object></child>",
                escape(title),
                escape(&keys::accel(keys))
            );
        }
        body += "</object></child>";
    }
    let (open, close) = if modern {
        ("<object class=\"AdwShortcutsDialog\" id=\"shortcuts\">", "")
    } else {
        (
            "<object class=\"GtkShortcutsWindow\" id=\"shortcuts\">\
             <property name=\"modal\">true</property>\
             <child><object class=\"GtkShortcutsSection\">\
             <property name=\"section-name\">all</property>\
             <property name=\"max-height\">14</property>",
            "</object></child>",
        )
    };
    let builder = gtk::Builder::new();
    if let Err(error) = builder.add_from_string(&format!(
        "<interface>{open}{body}{close}</object></interface>"
    )) {
        eprintln!("shortcuts: {error}");
        return;
    }
    if let Some(dialog) = builder.object::<adw::Dialog>("shortcuts") {
        dialog.set_title(wordcraft_gnome::t!("Keyboard Shortcuts"));
        dialog.present(Some(parent));
    } else if let Some(window) = builder.object::<gtk::Window>("shortcuts") {
        window.set_transient_for(Some(parent));
        window.present();
    }
}
