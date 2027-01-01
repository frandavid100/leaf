//! Host preferences, separate from the pinned WordCraft engine.
use std::path::PathBuf;
pub fn config_root() -> PathBuf {
    #[cfg(windows)]
    return windows_data_root("APPDATA").join("Leaf");
    #[cfg(not(windows))]
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        })
        .join("wordcraft-gnome")
}
pub fn dictionary_folder() -> Option<PathBuf> {
    read()["dictionary_folder"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}
pub fn set_dictionary_folder(folder: Option<&std::path::Path>) -> Result<(), String> {
    let value = match folder {
        Some(p) => serde_json::Value::String(
            p.to_str()
                .ok_or(wordcraft_gnome::t!(
                    "The folder name has characters that Leaf cannot use. Choose another folder."
                ))?
                .to_owned(),
        ),
        None => serde_json::Value::Null,
    };
    update("dictionary_folder", value)
}
pub fn recovery_root() -> PathBuf {
    #[cfg(windows)]
    return windows_data_root("LOCALAPPDATA").join("Leaf/recovery");
    #[cfg(not(windows))]
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("FLATPAK_ID")
                .and_then(|_| std::env::var_os("XDG_DATA_HOME"))
                .map(|p| PathBuf::from(p).join("state"))
        })
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")
        })
        .join("wordcraft-gnome/recovery")
}
/// 0 disabled, 1 recovery (default), 2 document file.
///
/// The autosave timer asks for this every second, so the parsed value is kept
/// in memory and the file is read again only when its path, size or
/// modification time changes. Edits made by other processes are still seen.
pub fn autosave_mode() -> u32 {
    type Stamp = (PathBuf, Option<(u64, std::time::SystemTime)>);
    static CACHE: std::sync::Mutex<Option<(Stamp, u32)>> = std::sync::Mutex::new(None);
    let path = config_root().join("preferences.json");
    let stamp = std::fs::metadata(&path)
        .ok()
        .and_then(|m| Some((m.len(), m.modified().ok()?)));
    let key = (path, stamp);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((cached, mode)) = cache.as_ref()
        && *cached == key
    {
        return *mode;
    }
    let mode = std::fs::read(&key.0)
        .ok()
        .and_then(|v| serde_json::from_slice::<serde_json::Value>(&v).ok())
        .and_then(|v| v["autosave"].as_u64())
        .filter(|v| *v <= 2)
        .unwrap_or(1) as u32;
    *cache = Some((key, mode));
    mode
}
pub fn set_autosave_mode(mode: u32) -> Result<(), String> {
    if mode > 2 {
        return Err(wordcraft_gnome::t!("Unknown Autosave Mode").into());
    }
    update("autosave", serde_json::json!(mode))
}
pub(crate) fn read() -> serde_json::Value {
    std::fs::read(config_root().join("preferences.json"))
        .ok()
        .and_then(|v| serde_json::from_slice(&v).ok())
        .filter(|v: &serde_json::Value| v.is_object())
        .unwrap_or_else(|| serde_json::json!({}))
}
pub(crate) fn update(key: &str, value: serde_json::Value) -> Result<(), String> {
    let dir = config_root();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut settings = read();
    settings[key] = value;
    let temp = dir.join(format!("preferences-{}.tmp", std::process::id()));
    std::fs::write(&temp, settings.to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(temp, dir.join("preferences.json")).map_err(|e| e.to_string())
}
pub fn default_language() -> Option<String> {
    read()["language"].as_str().map(str::to_owned)
}
pub fn set_default_language(tag: &str) -> Result<(), String> {
    let tag = wordcraft_engine::proof::lang::normalize_tag(tag).ok_or(wordcraft_gnome::t!(
        "Use a language tag such as es-ES or en-GB."
    ))?;
    update("language", serde_json::json!(tag))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowSize {
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}
/// The size of the last window closed, or `None` when it is missing or not usable.
pub fn window_size() -> Option<WindowSize> {
    let settings = read();
    let saved = &settings["window"];
    let length = |name: &str, least: i64| {
        saved[name]
            .as_i64()
            .filter(|v| (least..=16_384).contains(v))
            .map(|v| v as i32)
    };
    Some(WindowSize {
        width: length("width", 360)?,
        height: length("height", 420)?,
        maximized: saved["maximized"].as_bool().unwrap_or(false),
    })
}
pub fn set_window_size(size: WindowSize) -> Result<(), String> {
    if window_size() == Some(size) {
        return Ok(());
    }
    update(
        "window",
        serde_json::json!({
            "width": size.width,
            "height": size.height,
            "maximized": size.maximized,
        }),
    )
}
/// How documents are shown when they open: fitted to the window, or at a fixed zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    Fit(crate::viewer_layout::Fit),
    Zoom(f32),
}
pub fn view() -> View {
    use crate::viewer_layout::{Fit, MAX_ZOOM, MIN_ZOOM};
    let saved = &read()["view"];
    match (saved.as_str(), saved.as_f64()) {
        (Some("page"), _) => View::Fit(Fit::Page),
        (Some("spread"), _) => View::Fit(Fit::Spread),
        (_, Some(zoom)) if (f64::from(MIN_ZOOM)..=f64::from(MAX_ZOOM)).contains(&zoom) => {
            View::Zoom(zoom as f32)
        }
        _ => View::Fit(Fit::Width),
    }
}
pub fn set_view(new: View) -> Result<(), String> {
    use crate::viewer_layout::Fit;
    if view() == new {
        return Ok(());
    }
    update(
        "view",
        match new {
            View::Fit(Fit::Width) => serde_json::json!("width"),
            View::Fit(Fit::Page) => serde_json::json!("page"),
            View::Fit(Fit::Spread) => serde_json::json!("spread"),
            View::Zoom(zoom) => serde_json::json!(zoom),
        },
    )
}
pub fn sidebar_shown() -> bool {
    read()["sidebar"].as_bool().unwrap_or(true)
}
pub fn set_sidebar_shown(on: bool) -> Result<(), String> {
    if sidebar_shown() == on {
        return Ok(());
    }
    update("sidebar", serde_json::json!(on))
}
/// Whether the window always shows the word count.
pub fn word_counter() -> bool {
    read()["word_counter"].as_bool().unwrap_or(false)
}
pub fn set_word_counter(on: bool) -> Result<(), String> {
    update("word_counter", serde_json::json!(on))
}
/// Whether the person wrote their last equation in LaTeX.
pub fn equations_in_latex() -> bool {
    read()["equations_in_latex"].as_bool().unwrap_or(false)
}
pub fn set_equations_in_latex(on: bool) -> Result<(), String> {
    if equations_in_latex() == on {
        return Ok(());
    }
    update("equations_in_latex", serde_json::json!(on))
}
/// The last symbols and emoji inserted, newest first.
pub fn recent_symbols() -> Vec<String> {
    let mut symbols: Vec<String> =
        serde_json::from_value(read()["recent_symbols"].clone()).unwrap_or_default();
    symbols.truncate(10);
    symbols
}
pub fn add_recent_symbol(symbol: &str) -> Result<(), String> {
    let mut symbols = recent_symbols();
    symbols.retain(|other| other != symbol);
    symbols.insert(0, symbol.to_owned());
    symbols.truncate(10);
    update("recent_symbols", serde_json::json!(symbols))
}
/// The font of new documents and its size in points, when the person chose one.
pub fn document_font() -> Option<(String, f32)> {
    let settings = read();
    let saved = &settings["document_font"];
    let name = saved["name"].as_str().filter(|name| !name.is_empty())?;
    let size = saved["size"]
        .as_f64()
        .filter(|v| (1.0..=400.0).contains(v))?;
    Some((name.to_owned(), size as f32))
}
pub fn set_document_font(font: Option<(&str, f32)>) -> Result<(), String> {
    let value = font.map_or(
        serde_json::Value::Null,
        |(name, size)| serde_json::json!({"name": name, "size": size}),
    );
    update("document_font", value)
}
pub fn check_spelling() -> bool {
    read()["spelling"].as_bool().unwrap_or(true)
}
pub fn set_check_spelling(on: bool) -> Result<(), String> {
    update("spelling", serde_json::json!(on))
}

#[cfg(windows)]
fn windows_data_root(variable: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|p| {
                PathBuf::from(p).join(if variable == "APPDATA" {
                    "AppData/Roaming"
                } else {
                    "AppData/Local"
                })
            })
        })
        .unwrap_or_else(std::env::temp_dir)
}

#[cfg(windows)]
pub fn system_user_name() -> String {
    // A Windows login is not necessarily the author's full name. Ask in Preferences.
    String::new()
}
#[cfg(not(windows))]
pub fn system_user_name() -> String {
    let uid = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines().find_map(|l| {
                l.strip_prefix("Uid:")
                    .and_then(|v| v.split_whitespace().next())
                    .map(str::to_owned)
            })
        });
    if let (Some(uid), Ok(passwd)) = (uid, std::fs::read_to_string("/etc/passwd")) {
        if let Some(name) = real_name_from_passwd(&passwd, &uid) {
            return name;
        }
    }
    String::new()
}
#[cfg(any(not(windows), test))]
fn real_name_from_passwd(passwd: &str, uid: &str) -> Option<String> {
    passwd.lines().find_map(|line| {
        let f: Vec<_> = line.split(':').collect();
        (f.len() > 4 && f[2] == uid)
            .then(|| f[4].split(',').next().unwrap_or("").trim().to_owned())
            .filter(|s| !s.is_empty())
    })
}
#[cfg(test)]
mod names {
    #[test]
    fn default_uses_full_name_without_turning_login_into_a_real_name() {
        assert_eq!(
            super::real_name_from_passwd(
                "david:x:1000:1000:David Prieto,Room:/home/david:/bin/bash",
                "1000"
            )
            .as_deref(),
            Some("David Prieto")
        );
        assert_eq!(
            super::real_name_from_passwd("david:x:1000:1000::/home/david:/bin/bash", "1000"),
            None
        );
        assert_eq!(super::real_name_from_passwd("broken", "1000"), None);
    }
}
pub fn user_name() -> String {
    read()["user_name"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(system_user_name)
}
pub fn set_user_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err(wordcraft_gnome::t!("Enter your name.").into());
    }
    update("user_name", serde_json::json!(name.trim()))
}
/// 0 follows the system, 1 light, 2 dark.
pub fn theme() -> u32 {
    read()["theme"].as_u64().filter(|n| *n <= 2).unwrap_or(0) as u32
}
pub fn set_theme(mode: u32) -> Result<(), String> {
    if mode > 2 {
        return Err("Unknown theme".into());
    }
    update("theme", serde_json::json!(mode))
}

pub fn template_folder() -> Option<PathBuf> {
    read()["template_folder"]
        .as_str()
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}
pub fn set_template_folder(path: &std::path::Path) -> Result<(), String> {
    update(
        "template_folder",
        serde_json::json!(path.to_str().ok_or(
            "The file name has characters that Leaf cannot use. Rename the file and try again."
        )?),
    )
}
pub fn reset_template_folder() -> Result<(), String> {
    update("template_folder", serde_json::Value::Null)
}

pub fn toolbar(group: &str) -> Vec<(String, bool)> {
    crate::toolbar::normalize(group, &read()["toolbar"][group])
}
pub fn toolbar_placements(group: &str) -> Vec<(String, crate::toolbar::Placement)> {
    crate::toolbar::placements(group, &read()["toolbar"][group])
}
pub fn set_toolbar(group: &str, order: &[(String, bool)]) -> Result<(), String> {
    set_toolbar_placements(
        group,
        &order
            .iter()
            .map(|(id, on)| {
                (
                    id.clone(),
                    if *on {
                        crate::toolbar::Placement::IfRoom
                    } else {
                        crate::toolbar::Placement::More
                    },
                )
            })
            .collect::<Vec<_>>(),
    )
}
pub fn set_toolbar_placements(
    group: &str,
    order: &[(String, crate::toolbar::Placement)],
) -> Result<(), String> {
    if crate::toolbar::tools(group).is_empty() {
        return Err("Unknown toolbar group".into());
    }
    let value = serde_json::Value::Array(
        order
            .iter()
            .map(|(id, mode)| serde_json::json!({"id":id,"placement":mode.key()}))
            .collect(),
    );
    let normalized = crate::toolbar::placements(group, &value);
    let mut settings = read()["toolbar"].as_object().cloned().unwrap_or_default();
    settings.insert(
        group.into(),
        serde_json::Value::Array(
            normalized
                .iter()
                .map(|(id, mode)| serde_json::json!({"id":id,"placement":mode.key()}))
                .collect(),
        ),
    );
    update("toolbar", serde_json::Value::Object(settings))
}
