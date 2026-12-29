//! What failed in the first test of alpha.48: export, Tab in styled lists, changes and Shift+F3.
use super::*;
use wordcraft_doc::StoryRef;

async fn pause(milliseconds: u64) {
    glib::timeout_future(std::time::Duration::from_millis(milliseconds)).await;
}
async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..1200 {
        if done() {
            return;
        }
        pause(25).await;
    }
    panic!("timed out waiting for {what}");
}
fn body(ui: &Ui) -> String {
    let current = ui.current.borrow();
    let session = &current.as_ref().unwrap().session;
    session.doc.plain_text(StoryRef::Body)
}
/// How far the list puts the text of an item from the margin, in points.
fn indent(ui: &Ui, block: usize) -> Option<f32> {
    let current = ui.current.borrow();
    let doc = &current.as_ref().unwrap().session.doc;
    let paragraph = doc.para_at(&Pos::body(block, 0))?;
    let list = doc.styles.resolve_para(&paragraph.props).numbering?;
    Some(doc.numbering.level(list.num, list.level)?.indent)
}
/// How far down the page a paragraph is.
fn height(ui: &Ui, block: usize) -> f32 {
    let mut current = ui.current.borrow_mut();
    let layout = current.as_mut().unwrap().session.layout();
    layout.caret(&Pos::body(block, 0)).unwrap().top
}
fn block(ui: &Ui) -> u32 {
    let current = ui.current.borrow();
    current.as_ref().unwrap().session.sel.focus.path.0[0]
}
fn is_rtf(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|bytes| bytes.starts_with(b"{\\rtf") && bytes.len() > 100)
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    let folder = PathBuf::from(std::env::var_os("LEAF48_FOLDER").expect("LEAF48_FOLDER"));
    glib::spawn_future_local(async move {
        let host = ui.host.upgrade().unwrap();
        let act = |name: &str| gio::prelude::ActionGroupExt::activate_action(&window, name, None);
        let source = folder.join("word-edits.docx");
        window.set_title(Some("Leaf Retest48"));
        window.present();
        open_path(&host, &source);
        let ui = selected_ui(&host).unwrap();
        ui.document_box.grab_focus();
        pause(500).await;
        let before = body(&ui);

        // The format is chosen first and the file chooser proposes its name.
        act("export");
        until("the formats", || {
            window
                .visible_dialog()
                .is_some_and(|d| d.widget_name() == "export-dialog")
        })
        .await;
        let format = find_widget(&window.visible_dialog().unwrap(), "export-format")
            .and_downcast::<gtk::DropDown>()
            .unwrap();
        format.set_selected(1);
        pause(700).await;
        eprintln!("RETEST48_READY format");
        let copy = folder.join("word-edits.rtf");
        until("the exported RTF", || is_rtf(&copy)).await;
        // Save As also writes RTF, and the document is that file from then on.
        pause(700).await;
        act("save-as");
        eprintln!("RETEST48_READY save-as");
        let typed = folder.join("typed.rtf");
        until("the RTF of Save As", || is_rtf(&typed)).await;
        // In the Flatpak the portal gives the same file another folder.
        let name = document_path(&ui).and_then(|p| p.file_name().map(|n| n.to_owned()));
        assert_eq!(name.as_deref(), typed.file_name());
        assert_eq!(body(&ui), before);
        pause(700).await;

        ui.document_box.grab_focus();
        {
            let mut current = ui.current.borrow_mut();
            let session = &mut current.as_mut().unwrap().session;
            wordcraft_gnome::selection::set_caret(session, &Pos::body(2, 0), false).unwrap();
        }
        refresh_selection(&ui);
        pause(300).await;
        let lines = (height(&ui, 2), height(&ui, 3));
        eprintln!("RETEST48_READY tab");
        until("Tab in the list", || indent(&ui, 2) == Some(36.0)).await;
        assert_eq!(indent(&ui, 1), Some(18.0));
        assert_eq!((height(&ui, 2), height(&ui, 3)), lines, "only sideways");
        assert_eq!(body(&ui), before, "no tab is typed");
        eprintln!("RETEST48_READY back-tab");
        until("Shift+Tab in the list", || indent(&ui, 2) == Some(18.0)).await;
        assert_eq!(body(&ui), before);

        let review = ui.review.borrow().as_ref().unwrap().clone();
        review.filter.set_selected(2);
        review.show(None);
        let card = |n: usize| find_widget(&review.content, &format!("review-change-{n}"));
        until("the change", || card(0).is_some()).await;
        assert!(card(1).is_none(), "one edit is one change");
        pause(500).await;
        eprintln!("RETEST48_READY changes");
        pause(1200).await;
        let all = find_widget(window.upcast_ref::<gtk::Widget>(), "review-accept-all")
            .and_then(|w| w.downcast::<gtk::Button>().ok())
            .unwrap();
        all.emit_clicked();
        until("no changes left", || card(0).is_none()).await;
        assert!(body(&ui).contains("Cambia todo en esta frase."));

        ui.document_box.grab_focus();
        selected_command(&ui, "docStart", false);
        pause(300).await;
        let before = body(&ui);
        eprintln!("RETEST48_READY find");
        until("the second match", || block(&ui) == 3).await;
        eprintln!("RETEST48_READY previous");
        until("Shift+F3", || block(&ui) == 0).await;
        assert_eq!(body(&ui), before, "Shift+F3 leaves the letters");
        eprintln!("RETEST48_UI_OK");
        std::process::exit(0);
    });
}
