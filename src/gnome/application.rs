use super::*;

/// Draw with GTK itself, and without loading OpenGL, where there is no graphics card. What
/// the user has chosen in these variables stays.
fn choose_renderer() {
    let set = |name| std::env::var_os(name).is_some();
    if !cfg!(target_os = "linux") || ["GDK_DEBUG", "GDK_DISABLE", "GDK_GL"].into_iter().any(set) {
        return;
    }
    let software = match std::env::var_os("GSK_RENDERER") {
        Some(chosen) => chosen == "cairo",
        None => !wordcraft_gnome::graphics::has_card(Path::new("/dev"), Path::new("/sys")),
    };
    if !software {
        return;
    }
    let (name, value) = if gtk::minor_version() >= 16 {
        ("GDK_DISABLE", "gl,vulkan")
    } else {
        ("GDK_DEBUG", "gl-disable,vulkan-disable")
    };
    // SAFETY: called first of all, before any other thread exists.
    unsafe {
        std::env::set_var("GSK_RENDERER", "cairo");
        std::env::set_var(name, value);
    }
}

pub(super) fn run() {
    wordcraft_gnome::memory::keep_little();
    choose_renderer();
    wordcraft_gnome::i18n::init();
    if diagnostics::startup_commands::run_command() {
        return;
    }
    if diagnostics::flag("--version") {
        println!("Leaf {APP_VERSION}");
        return;
    }
    if diagnostics::flag("--language-data-licenses") {
        assert!(
            wordcraft_engine::proof::packs::embedded_locales().contains(&"en-us"),
            "release must embed its pinned Language data"
        );
        for (title, text) in wordcraft_engine::proof::packs::licence_texts() {
            println!("{title}\n\n{text}\n");
        }
        return;
    }
    glib::set_application_name("Leaf");
    let input_files: Vec<_> = std::env::args_os()
        .skip(1)
        .filter(|a| !a.to_string_lossy().starts_with("--"))
        .collect();
    let sample_on_start = diagnostics::flag("--test-document");
    let sidebar_on_start = diagnostics::flag("--sidebar");
    let narrow_on_start = diagnostics::flag("--narrow");
    let dark_on_start = diagnostics::flag("--dark");
    let selection_demo = diagnostics::flag("--select-demo");
    let editing_demo = diagnostics::flag("--edit-demo");
    let formatting_demo = diagnostics::flag("--format-demo");
    // Files opened from the file manager reach the Leaf that is already running. Diagnostics
    // keep their own process, so several of them and a normal Leaf can run at once.
    let new_window = diagnostics::flag(NEW_WINDOW);
    let shared = !diagnostics::any_flag(|flag| flag.starts_with("--") && flag != NEW_WINDOW);
    // GTK writes the application menu as it starts, so its translations have to be found before.
    #[cfg(target_os = "macos")]
    if adw::init().is_ok() {
        wordcraft_gnome::i18n::use_packaged_toolkit_catalogs();
    }
    let app = Application::builder()
        .application_id(app_id())
        .flags(if shared {
            // A Mac sends the documents opened from Finder in a message, not as arguments, and GTK
            // only passes it on to an application with this flag.
            let mut flags = gio::ApplicationFlags::HANDLES_COMMAND_LINE;
            flags.set(
                gio::ApplicationFlags::HANDLES_OPEN,
                cfg!(target_os = "macos"),
            );
            flags
        } else {
            gio::ApplicationFlags::NON_UNIQUE
        })
        .build();
    let first_file = shared.then(|| input_files.first().cloned()).flatten();
    app.connect_startup(move |app| {
        show_spin_rows();
        // This process is the one that will show it: the others only send their files here.
        if let Some(file) = &first_file {
            read_ahead(&gio::File::for_commandline_arg(file));
        }
        if cfg!(target_os = "macos") {
            system_menu(app);
        }
        // Diagnostics never look for new versions.
        #[cfg(target_os = "macos")]
        if shared {
            glib::idle_add_local_once(updates::start);
        }
        if let Some(display) = gdk::Display::default() {
            let icons = gtk::IconTheme::for_display(&display);
            if let Ok(exe) = std::env::current_exe() {
                if let Some(root) = exe.parent().and_then(Path::parent) {
                    icons.add_search_path(root.join("share/icons"));
                }
            }
            icons.add_search_path(Path::new(env!("CARGO_MANIFEST_DIR")).join("data/icons"));
            super::icons::install(&icons);
        }
        gtk::Window::set_default_icon_name(app_id());
        apply_theme(wordcraft_gnome::preferences::theme());
    });
    app.connect_activate(move |app| {
        if !input_files.is_empty() {
            for argument in &input_files {
                let file = gio::File::for_commandline_arg(argument);
                let result = file
                    .path()
                    .ok_or_else(|| {
                        wordcraft_gnome::t!("Only local files are supported").to_string()
                    })
                    .and_then(|path| {
                        open_document(&path).map(|session| {
                            (
                                session,
                                path.file_name()
                                    .map(|s| s.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| wordcraft_gnome::t!("Document").into()),
                            )
                        })
                    });
                match result {
                    Ok(initial) => {
                        if diagnostics::flag("--launch-file-test") {
                            assert!(initial.1.contains("launch-test"));
                            assert!(
                                initial
                                    .0
                                    .doc
                                    .plain_text(wordcraft_doc::StoryRef::Body)
                                    .contains("Leaf launch test")
                            );
                        }
                        let window = make_window(
                            app,
                            false,
                            true,
                            false,
                            false,
                            false,
                            false,
                            false,
                            Some(initial),
                        );
                        if let (Some(path), Some(ui)) = (file.path(), window_document(&window)) {
                            reopen::shows_file(&ui, &path);
                        }
                        if diagnostics::flag("--launch-file-test") {
                            let app = app.clone();
                            glib::timeout_add_local_once(
                                std::time::Duration::from_millis(1600),
                                move || {
                                    assert!(
                                        window.is_visible(),
                                        "external document window is visible"
                                    );
                                    eprintln!("LAUNCH_FILE_OK");
                                    app.quit();
                                },
                            );
                        }
                    }
                    Err(error) => {
                        if diagnostics::flag("--launch-file-test") {
                            panic!("external file failed: {error}");
                        }
                        let window =
                            make_window(app, false, true, false, false, false, false, false, None);
                        if let (true, Some(path), Some(ui)) = (
                            wordcraft_engine::io::needs_password(&error),
                            file.path(),
                            window_document(&window),
                        ) {
                            if let Some(host) = ui.host.upgrade() {
                                passwords::ask(&host, &path);
                            }
                            continue;
                        }
                        let dialog = adw::AlertDialog::new(
                            Some(wordcraft_gnome::t!("Could Not Open Document")),
                            Some(&error),
                        );
                        dialog.add_response("close", wordcraft_gnome::t!("Close"));
                        dialog.present(Some(&window));
                    }
                }
            }
            return;
        }
        if diagnostics::flag("--multiwindow-test") {
            diagnostics::startup_commands::multiwindow_test(app);
            return;
        }
        make_window(
            app,
            sample_on_start,
            sidebar_on_start,
            narrow_on_start,
            dark_on_start,
            selection_demo,
            editing_demo,
            formatting_demo,
            None,
        );
    });
    app.connect_shutdown(|_| {
        shutdown_workspaces();
        wordcraft_gnome::dictionaries::shutdown();
    });
    if !shared {
        app.run_with_args(&["wordcraft-gnome"]);
        return;
    }
    let mut arguments = vec!["wordcraft-gnome".to_owned()];
    if new_window {
        arguments.push(NEW_WINDOW.into());
    }
    // A URI keeps relative paths and any file name intact on the way to the other process.
    arguments.extend(
        std::env::args_os()
            .skip(1)
            .filter(|argument| argument.to_str() != Some(NEW_WINDOW))
            .map(|argument| gio::File::for_commandline_arg(argument).uri().into()),
    );
    app.connect_command_line(|app, line| {
        let arguments = line.arguments();
        let new_window = arguments.iter().any(|a| a.to_str() == Some(NEW_WINDOW));
        let files: Vec<_> = arguments
            .iter()
            .skip(1)
            .filter(|argument| argument.to_str() != Some(NEW_WINDOW))
            .map(gio::File::for_commandline_arg)
            .collect();
        receive(app, new_window, &files);
        glib::ExitCode::SUCCESS
    });
    if cfg!(target_os = "macos") {
        app.connect_open(|app, files, _| {
            receive(app, false, files);
            glib::MainContext::default().wakeup();
        });
    }
    app.run_with_args(&arguments);
}

const NEW_WINDOW: &str = "--new-window";

/// A Mac shows a menu with the name of the application, which looks for these actions in the
/// application and not in its window. Quitting from the Dock or closing the session uses the
/// same action: without it macOS ends Leaf at once, with no question about unsaved changes.
fn system_menu(app: &Application) {
    for name in ["about", "preferences", "quit"] {
        let action = gio::SimpleAction::new(name, None);
        let app_weak = app.downgrade();
        action.connect_activate(move |_, _| {
            let Some(app) = app_weak.upgrade() else {
                return;
            };
            match current_workspace(&app) {
                Some(host) => {
                    host.window.present();
                    gio::prelude::ActionGroupExt::activate_action(&host.window, name, None);
                }
                None if name == "quit" => app.quit(),
                None => {}
            }
            // A message from the system does not wake the loop that shows the question.
            glib::MainContext::default().wakeup();
        });
        app.add_action(&action);
    }
    app.set_accels_for_action("app.preferences", &[&*keys::accel("<Control>comma")]);
    app.set_accels_for_action("app.quit", &[&*keys::accel("<Control>q")]);
}

/// The window in use, or the last one opened.
pub(super) fn current_workspace(app: &Application) -> Option<Rc<Workspace>> {
    let current = app.active_window();
    WORKSPACES.with(|hosts| {
        let hosts = hosts.borrow();
        let active = hosts
            .iter()
            .find(|host| Some(host.window.upcast_ref::<gtk::Window>()) == current.as_ref());
        active.or_else(|| hosts.last()).cloned()
    })
}

/// Show what was asked for, from this process or from another one that already ended.
fn receive(app: &Application, new_window: bool, files: &[gio::File]) {
    let open = current_workspace(app);
    let host = match open {
        Some(host) if !new_window => host,
        _ => {
            if let Some(file) = files.first() {
                read_ahead(file);
            }
            let window = make_window(
                app,
                false,
                files.is_empty(),
                false,
                false,
                false,
                false,
                false,
                None,
            );
            match window_document(&window).and_then(|ui| ui.host.upgrade()) {
                Some(host) => host,
                None => return,
            }
        }
    };
    host.window.present();
    open_files(&host, files);
}
