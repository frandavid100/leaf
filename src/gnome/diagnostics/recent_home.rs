//! Recent documents in Home: their pages, passwords, renaming and clearing.
use super::*;

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        glib::timeout_future(std::time::Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {what}");
}
fn cards(ui: &Ui) -> Vec<gtk::Button> {
    let mut found = Vec::new();
    let group = find_widget(&ui.template_slot, "start-history").filter(|g| g.is_visible());
    let mut child = group
        .and_then(|group| group.last_child())
        .and_then(|strip| strip.first_child());
    while let Some(card) = child {
        child = card.next_sibling();
        found.push(card.downcast().unwrap());
    }
    found
}
fn card(ui: &Ui, name: &str) -> Option<gtk::Button> {
    let named = |card: &gtk::Button| card.tooltip_text().is_some_and(|t| t.starts_with(name));
    cards(ui).into_iter().find(named)
}
fn shows_page(ui: &Ui, name: &str) -> bool {
    card(ui, name)
        .and_then(|card| find_widget(&card, "recent-preview"))
        .and_then(|slot| slot.first_child())
        .is_some_and(|child| child.is::<gtk::Picture>())
}
fn icon(ui: &Ui, name: &str) -> Option<String> {
    let slot = find_widget(&card(ui, name)?, "recent-preview")?;
    let image = slot.first_child()?.downcast::<gtk::Image>().ok()?;
    let icon = image.gicon()?.downcast::<gio::ThemedIcon>().ok()?;
    Some(icon.names().first()?.to_string())
}
fn titles(ui: &Ui) -> Vec<String> {
    ["start-recovery", "start-templates", "start-history"]
        .iter()
        .filter_map(|name| find_widget(&ui.template_slot, name))
        .filter(|group| group.is_visible())
        .filter_map(|group| find_widget(&group, "start-section-title"))
        .filter(|title| title.is_visible())
        .map(|title| title.downcast::<gtk::Label>().unwrap().text().into())
        .collect()
}

async fn check(host: &Rc<Workspace>, app: &Application, folder: &Path) {
    const LOCK: &str = "system-lock-screen-symbolic";
    let home = selected_ui(host).unwrap();
    assert!(titles(&home).is_empty() && cards(&home).is_empty());
    let (first, second) = (folder.join("first draft.docx"), folder.join("second.odt"));
    for path in [&first, &second] {
        let mut session = Session::new(wordcraft_doc::Document::from_text("one two three"));
        wordcraft_gnome::saving::save(&mut session, path).unwrap();
    }
    // Known from before Leaf kept their pages: only the kind of file is shown.
    recent::remember(&second);
    until("a document without a page", || {
        card(&home, "second.odt").is_some()
    })
    .await;
    assert!(!shows_page(&home, "second.odt") && icon(&home, "second.odt").as_deref() != Some(LOCK));
    assert_eq!(titles(&home), [wordcraft_gnome::t!("History")]);

    // A card does the same as the entry of the menu: it opens in this blank tab.
    card(&home, "second.odt").unwrap().emit_clicked();
    until("the document", || home.source_path.borrow().is_some()).await;
    assert_eq!(host.tabs.n_pages(), 1);
    blank_tab(app, host);
    let home = selected_ui(host).unwrap();
    until("the page of the opened document", || {
        shows_page(&home, "second.odt")
    })
    .await;
    open_path(host, &first);
    until("the other document", || {
        selected_ui(host).is_some_and(|ui| ui.source_path.borrow().is_some())
    })
    .await;
    let edited = selected_ui(host).unwrap();
    blank_tab(app, host);
    let home = selected_ui(host).unwrap();
    until("both pages", || {
        shows_page(&home, "first draft.docx") && shows_page(&home, "second.odt")
    })
    .await;

    let kept = glib::user_cache_dir().join("leaf/recent");
    let sizes = || -> Vec<u64> {
        let files = std::fs::read_dir(&kept).into_iter().flatten().flatten();
        files.map(|file| file.metadata().unwrap().len()).collect()
    };
    let protect = |password: Option<&str>| {
        if let Some(doc) = edited.current.borrow_mut().as_mut() {
            wordcraft_gnome::saving::set_password(&mut doc.session, password).unwrap();
        }
        assert!(save_to(&edited, &first));
    };
    protect(Some("secret"));
    assert_eq!(
        sizes().iter().filter(|size| **size == 0).count(),
        1,
        "removed at once"
    );
    until("the padlock", || {
        icon(&home, "first draft.docx").as_deref() == Some(LOCK)
    })
    .await;
    protect(None);
    until("the page without password", || {
        shows_page(&home, "first draft.docx")
    })
    .await;

    // Missing files leave the list, as in the menu.
    std::fs::remove_file(&second).unwrap();
    templates::refresh_history();
    until("the missing file to leave", || cards(&home).len() == 1).await;
    recent::clear();
    assert!(!kept.exists());
    until("the empty history", || {
        cards(&home).is_empty() && titles(&home).is_empty()
    })
    .await;
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, app: &Application) {
    let (host, window, app) = (ui.host.upgrade().unwrap(), window.clone(), app.clone());
    glib::spawn_future_local(async move {
        let folder = std::env::temp_dir().join(format!("leaf-recent-home-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        check(&host, &app, &folder).await;
        std::fs::remove_dir_all(&folder).unwrap();
        eprintln!("RECENT_HOME_UI_OK");
        window.destroy();
        app.quit();
    });
}
