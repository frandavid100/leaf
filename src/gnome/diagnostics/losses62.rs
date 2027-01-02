//! The button that says which parts of a file are neither shown nor kept.
use super::*;
use std::io::{Read, Write};

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        glib::timeout_future(std::time::Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {what}");
}

/// An ODT file with a field of a database, which Leaf reads as its text.
fn foreign(folder: &Path) -> PathBuf {
    let doc = wordcraft_doc::Document::from_text("Prices");
    let bytes = wordcraft_formats::odt::export(&doc).unwrap();
    let mut package = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let path = folder.join("foreign.odt");
    let mut out = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for i in 0..package.len() {
        let mut part = package.by_index(i).unwrap();
        let name = part.name().unwrap().into_owned();
        let mut content = Vec::new();
        part.read_to_end(&mut content).unwrap();
        if name == "content.xml" {
            let xml = String::from_utf8(content).unwrap();
            let field = r#"<text:database-display text:table-name="t" text:table-type="table" text:column-name="c">Prices</text:database-display>"#;
            assert!(xml.contains(">Prices<"));
            content = xml.replace(">Prices<", &format!(">{field}<")).into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        out.write_all(&content).unwrap();
    }
    out.finish().unwrap();
    path
}

/// An ODT file that Leaf wrote with line numbers and a field of a mailing.
fn only_for_leaf(folder: &Path) -> PathBuf {
    let mut session = Session::new(wordcraft_doc::Document::from_text("Prices"));
    for (command, args) in [
        (
            "layout.lineNumbers",
            serde_json::json!({"mode": "continuous"}),
        ),
        (
            "insert.field",
            serde_json::json!({"instr": "MERGEFIELD Name", "result": "Ana"}),
        ),
    ] {
        session.run(command, &args).unwrap();
    }
    let path = folder.join("own.odt");
    wordcraft_gnome::saving::save(&mut session, &path).unwrap();
    path
}

/// A document with a table, with or without a drawing with a shadow above it.
fn file(folder: &Path, name: &str, shadow: bool) -> PathBuf {
    let mut session = Session::new(wordcraft_doc::Document::from_text("Prices"));
    session
        .run("insert.table", &serde_json::json!({"rows": 2, "cols": 2}))
        .unwrap();
    let bytes = wordcraft_engine::io::save_bytes(name, &session.doc).unwrap();
    let mut package = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let path = folder.join(name);
    let mut out = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for i in 0..package.len() {
        let mut part = package.by_index(i).unwrap();
        let name = part.name().unwrap().into_owned();
        let mut content = Vec::new();
        part.read_to_end(&mut content).unwrap();
        if shadow && name == "word/document.xml" {
            let xml = String::from_utf8(content).unwrap();
            assert!(xml.contains("<w:body>"));
            content = xml
                .replace(
                    "<w:body>",
                    r#"<w:body><w:p><w:r><w:drawing xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:effectLst><a:outerShdw blurRad="1"/></a:effectLst></w:drawing></w:r></w:p>"#,
                )
                .into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        out.write_all(&content).unwrap();
    }
    out.finish().unwrap();
    path
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        let folder = std::env::temp_dir().join(format!("leaf-losses62-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let open = |path: &Path| {
            let session = open_document(path).unwrap();
            opened(&ui, session, "Prices");
            reopen::shows_file(&ui, path);
        };
        let button = ui.losses.button().clone();
        window.set_title(Some("Leaf Losses62"));
        window.present();

        // A file that loses nothing says nothing.
        open(&file(&folder, "plain.docx", false));
        glib::timeout_future(std::time::Duration::from_millis(1500)).await;
        assert!(!button.is_visible());

        open(&file(&folder, "shadow.docx", true));
        until("the notice", || button.is_visible()).await;
        glib::timeout_future(std::time::Duration::from_millis(500)).await;
        let middle =
            gtk::graphene::Point::new(button.width() as f32 / 2., button.height() as f32 / 2.);
        let at = button.compute_point(&window, &middle).unwrap();
        // The window's shadow is part of its X11 surface.
        let (dx, dy) = window.surface_transform();
        let scale = f64::from(window.scale_factor());
        eprintln!(
            "LOSSES62_POINT button {} {}",
            ((f64::from(at.x()) + dx) * scale) as i32,
            ((f64::from(at.y()) + dy) * scale) as i32
        );
        let popover = button.popover().unwrap();
        until("the explanation", || popover.is_visible()).await;
        eprintln!("LOSSES62_READY open");
        until("Escape", || !popover.is_visible()).await;

        // Building the pages again keeps the notice; saving over the file ends it.
        ui.document_box.grab_focus();
        eprintln!("LOSSES62_READY type");
        until("the new text", || ui.dirty.get()).await;
        glib::timeout_future(std::time::Duration::from_millis(500)).await;
        assert!(button.is_visible());
        eprintln!("LOSSES62_READY save");
        until("the notice to go", || !button.is_visible()).await;
        assert!(!ui.dirty.get());

        // ODT files: what Leaf may lose of another application's, and what only Leaf shows. Then
        // an older Word file, which is never written over.
        for (name, path, icon) in [
            ("foreign", foreign(&folder), "dialog-warning-symbolic"),
            ("own", only_for_leaf(&folder), "dialog-information-symbolic"),
            (
                "older",
                PathBuf::from("tests/fixtures/older-form.doc"),
                "dialog-warning-symbolic",
            ),
        ] {
            open(&path);
            until(name, || {
                button.is_visible() && button.icon_name().as_deref() == Some(icon)
            })
            .await;
            glib::timeout_future(std::time::Duration::from_millis(500)).await;
            eprintln!("LOSSES62_READY {name}-closed");
            until("the explanation", || popover.is_visible()).await;
            eprintln!("LOSSES62_READY {name}-open");
            until("Escape", || !popover.is_visible()).await;
        }
        std::fs::remove_dir_all(&folder).unwrap();
        eprintln!("LOSSES62_UI_OK");
        std::process::exit(0);
    });
}
