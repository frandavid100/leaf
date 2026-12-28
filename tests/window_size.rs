//! The remembered window size. Alone in its file because it changes the environment.
use wordcraft_gnome::preferences::{self, WindowSize};

#[test]
fn window_size_is_remembered_and_unusable_values_are_ignored() {
    let root = std::env::temp_dir().join(format!("leaf-window-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let name = if cfg!(windows) {
        "APPDATA"
    } else {
        "XDG_CONFIG_HOME"
    };
    // This is the only test in the process.
    unsafe { std::env::set_var(name, &root) };
    assert_eq!(preferences::window_size(), None);
    let size = WindowSize {
        width: 900,
        height: 700,
        maximized: true,
    };
    preferences::set_autosave_mode(2).unwrap();
    preferences::set_window_size(size).unwrap();
    assert_eq!(preferences::window_size(), Some(size));
    assert_eq!(preferences::autosave_mode(), 2, "other settings stay");
    std::fs::write(
        preferences::config_root().join("preferences.json"),
        r#"{"window":{"width":5,"height":900}}"#,
    )
    .unwrap();
    assert_eq!(preferences::window_size(), None);
    std::fs::remove_dir_all(root).unwrap();
}
