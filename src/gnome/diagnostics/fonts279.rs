//! Missing-font notice without the system installer (issue #279): several
//! families and tabs, failed and cancelled downloads, no font viewer, live
//! refresh. `tools/font279-flow-test.sh` provides the clean home and the proxy.
use super::*;
use serde_json::json;
use wordcraft_gnome::font_install as fonts;

const FAMILY: &str = "Lfaaa";
const SECOND: &str = "Lfbbb";

async fn settle() {
    glib::timeout_future(std::time::Duration::from_millis(500)).await;
}
/// The bundled Inter under another name of the same length: a font no host has.
fn renamed(face: usize, name: &str) -> Vec<u8> {
    let utf16 = |s: &str| {
        s.encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect::<Vec<_>>()
    };
    let mut bytes = wordcraft_fonts::bundled()[face].to_vec();
    for (from, to) in [
        (utf16("Inter"), utf16(name)),
        (b"Inter".to_vec(), name.as_bytes().to_vec()),
    ] {
        let found = bytes
            .windows(from.len())
            .enumerate()
            .filter(|(_, w)| *w == from)
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        for i in found {
            bytes[i..i + to.len()].copy_from_slice(&to);
        }
    }
    assert!(fonts::validate(&bytes, Some(name)).is_ok());
    bytes
}
fn face(style: &str) -> usize {
    let db = wordcraft_fonts::FontDb::global().face("Inter", style);
    wordcraft_fonts::bundled()
        .iter()
        .position(|b| *b == db.data())
        .unwrap()
}
fn saved(folder: &Path, name: &str, rows: &[(&str, bool)]) -> PathBuf {
    let text = vec!["Font sample"; rows.len()].join("\n");
    let mut s = Session::new(wordcraft_doc::Document::from_text(&text));
    for (i, (font, bold)) in rows.iter().enumerate() {
        selection::select_range(&mut s, &Pos::body(i, 0), &Pos::body(i, 11)).unwrap();
        s.run("format.font", &json!({"name":font})).unwrap();
        s.run("format.set", &json!({"props":{"bold":bold}}))
            .unwrap();
    }
    let path = folder.join(name);
    wordcraft_gnome::saving::save(&mut s, &path).unwrap();
    path
}
type State = (
    wordcraft_doc::Document,
    wordcraft_engine::Selection,
    usize,
    bool,
);
fn state(ui: &Ui) -> State {
    let value = ui.current.borrow();
    let s = &value.as_ref().unwrap().session;
    (s.doc.clone(), s.sel.clone(), s.undo_depth(), ui.dirty.get())
}
fn missing(ui: &Ui) -> Vec<(String, Vec<&'static str>)> {
    fonts::missing(&mut ui.current.borrow_mut().as_mut().unwrap().session)
        .into_iter()
        .map(|f| (f.font, f.faces))
        .collect()
}
fn rendered(ui: &Ui) -> Vec<u8> {
    wordcraft_gnome::render_page(
        &mut ui.current.borrow_mut().as_mut().unwrap().session,
        0,
        1.,
    )
    .unwrap()
    .rgba
}
fn texts(root: &gtk::Widget) -> String {
    let mut out = root
        .downcast_ref::<gtk::Label>()
        .map(|l| format!("{}\n", l.text()))
        .unwrap_or_default();
    let mut child = root.first_child();
    while let Some(w) = child {
        out += &texts(&w);
        child = w.next_sibling();
    }
    out
}
/// The banner of a document whose fonts are not installed.
fn notice(ui: &Ui) -> Option<String> {
    let banner = ui.notices.banner();
    banner.is_revealed().then(|| banner.title().into())
}
fn alert(window: &ApplicationWindow) -> Option<adw::AlertDialog> {
    window.visible_dialog().and_downcast()
}
fn press(dialog: &adw::Dialog, name: &str) -> gtk::Button {
    let button = find_widget(dialog, name)
        .unwrap_or_else(|| panic!("missing {name}"))
        .downcast::<gtk::Button>()
        .unwrap();
    button.emit_clicked();
    button
}
fn status(dialog: &adw::Dialog) -> String {
    find_widget(dialog, "font-install-status")
        .and_downcast::<gtk::Label>()
        .unwrap()
        .text()
        .into()
}
fn downloads() -> usize {
    fn count(folder: &Path) -> usize {
        std::fs::read_dir(folder).map_or(0, |entries| {
            entries
                .flatten()
                .map(|e| {
                    if e.path().is_dir() {
                        count(&e.path())
                    } else {
                        1
                    }
                })
                .sum()
        })
    }
    count(&glib::user_cache_dir().join("leaf/font-downloads"))
}
fn open_tab(app: &Application, host: &Rc<Workspace>, path: &Path) -> Rc<Ui> {
    build_tab(
        app,
        host,
        false,
        true,
        false,
        false,
        false,
        false,
        false,
        Some((
            open_document(path).unwrap(),
            path.file_name().unwrap().to_string_lossy().into_owned(),
        )),
    );
    host.docs.borrow().last().unwrap().1.clone()
}

pub(in crate::gnome) fn flow(ui: &Rc<Ui>, window: &ApplicationWindow, app: &Application) {
    let (ui, window, app) = (ui.clone(), window.clone(), app.clone());
    glib::spawn_future_local(async move {
        let work = PathBuf::from(std::env::var("LEAF279_WORK").expect("run font279-flow-test.sh"));
        let installed = PathBuf::from(std::env::var("HOME").unwrap()).join(".local/share/fonts");
        std::fs::create_dir_all(&installed).unwrap();
        let host = ui.host.upgrade().unwrap();
        for name in ["Poppins", FAMILY, SECOND] {
            assert!(!fonts::available(name), "{name} must not be installed");
        }

        // One notice names every missing family, and closing it changes nothing.
        let first = saved(
            &work,
            "first.docx",
            &[("Poppins", false), (FAMILY, false), (FAMILY, true)],
        );
        opened(&ui, open_document(&first).unwrap(), "first.docx");
        settle().await;
        let before = state(&ui);
        assert!(!before.3, "opening must not mark the document as modified");
        let text = notice(&ui).expect("missing-font notice");
        assert!(
            text.contains('2'),
            "one notice counts both families: {text}"
        );
        assert!(
            window.visible_dialog().is_none(),
            "the notice does not interrupt"
        );
        // Its button opens the list, which names them, and the notice goes away.
        ui.notices
            .banner()
            .emit_by_name::<()>("button-clicked", &[]);
        settle().await;
        let dialog = ui.font_install_dialog.borrow().clone().unwrap();
        let text = texts(dialog.upcast_ref());
        assert!(text.contains("Poppins") && text.contains(FAMILY));
        dialog.close();
        settle().await;
        assert_eq!(notice(&ui), None, "the notice came back");
        layout_pages(&ui);
        refresh_pages(&ui);
        settle().await;
        assert_eq!(notice(&ui), None, "a layout repeated it");
        assert!(before == state(&ui), "the document changed");

        // A failed download explains itself and can be retried.
        font_install::show(&ui);
        settle().await;
        let dialog = ui.font_install_dialog.borrow().clone().unwrap();
        assert!(texts(dialog.upcast_ref()).contains(FAMILY));
        let button = press(&dialog, "font-download-Regular");
        for _ in 0..40 {
            if button.is_sensitive() {
                break;
            }
            settle().await;
        }
        assert!(button.is_sensitive());
        assert_eq!(
            button.label().as_deref(),
            Some(wordcraft_gnome::t!("Download and Open"))
        );
        assert!(status(&dialog).starts_with(wordcraft_gnome::t!(
            "Could not download this font. Check your connection and try again, or open a local font file."
        )));
        assert_eq!(downloads(), 0);
        assert!(before == state(&ui), "the document changed");

        // Closing the dialog cancels a download that is still running.
        std::fs::write(work.join("hang"), "").unwrap();
        let button = press(&dialog, "font-download-Regular");
        settle().await;
        assert!(!button.is_sensitive() && work.join("held").exists());
        dialog.close();
        settle().await;
        std::fs::remove_file(work.join("hang")).unwrap();
        settle().await;
        assert!(window.visible_dialog().is_none());
        assert_eq!(downloads(), 0);
        assert!(before == state(&ui), "the document changed");

        // Without a font viewer the file can still be saved.
        font_install::show(&ui);
        settle().await;
        let dialog = ui.font_install_dialog.borrow().clone().unwrap();
        let file = work.join("sample.ttf");
        std::fs::write(&file, renamed(face("Regular"), FAMILY)).unwrap();
        font_install::launch(
            &dialog,
            &file,
            &find_widget(&dialog, "font-install-status")
                .and_downcast()
                .unwrap(),
        );
        settle().await;
        let failed = alert(&window).expect("no-viewer explanation");
        assert!(texts(failed.upcast_ref()).contains(wordcraft_gnome::t!("Save Font File…")));
        failed.close();
        settle().await;
        dialog.close();
        settle().await;

        // Each tab announces its own fonts, over its own document.
        let second = saved(
            &work,
            "second.odt",
            &[(FAMILY, true), (SECOND, false), (SECOND, true)],
        );
        let other = open_tab(&app, &host, &second);
        settle().await;
        settle().await;
        assert!(
            notice(&other).is_some_and(|text| text.contains('2')),
            "notice in the second tab"
        );
        let known = saved(
            &work,
            "known.docx",
            &[("Inter", true), ("Inter SemiBold", false)],
        );
        let third = open_tab(&app, &host, &known);
        settle().await;
        settle().await;
        assert_eq!(notice(&third), None, "available fonts announced");
        assert_eq!(missing(&third), []);
        let page = |ui: &Rc<Ui>| {
            host.docs
                .borrow()
                .iter()
                .find(|(_, u)| Rc::ptr_eq(u, ui))
                .unwrap()
                .0
                .clone()
        };
        host.tabs.set_selected_page(&page(&ui));
        settle().await;
        assert_eq!(notice(&ui), None, "changing tab repeated it");
        assert!(notice(&other).is_some());

        // Installing from the first tab reaches every open document, face by face.
        let states = [state(&ui), state(&other)];
        font_install::show(&ui);
        settle().await;
        let dialog = ui.font_install_dialog.borrow().clone().unwrap();
        for (file, name) in [("one.ttf", FAMILY), ("two.ttf", SECOND)] {
            std::fs::write(installed.join(file), renamed(face("Regular"), name)).unwrap();
        }
        press(&dialog, "font-install-check");
        settle().await;
        assert_eq!(
            missing(&ui),
            [("Poppins".into(), vec![]), (FAMILY.into(), vec!["Bold"])]
        );
        assert_eq!(
            missing(&other).len(),
            2,
            "both Bold faces are still missing"
        );
        assert!(status(&dialog).contains("Poppins"));
        let images = [rendered(&ui), rendered(&other)];
        for (file, name) in [("three.ttf", FAMILY), ("four.ttf", SECOND)] {
            std::fs::write(installed.join(file), renamed(face("Bold"), name)).unwrap();
        }
        press(&dialog, "font-install-check");
        settle().await;
        assert_eq!(missing(&ui), [("Poppins".into(), vec![])]);
        assert_eq!(missing(&other), []);
        assert_eq!(notice(&other), None, "nothing is missing any more");
        assert!(images[0] != rendered(&ui));
        assert!(images[1] != rendered(&other));
        assert!(
            states == [state(&ui), state(&other)],
            "installing changed a document"
        );
        let listed = texts(dialog.upcast_ref());
        assert!(
            !listed.contains(FAMILY),
            "the list still offers an installed font: {listed}"
        );
        dialog.close();
        settle().await;
        eprintln!("FONT279_FLOW_OK");
        app.quit();
    });
}
