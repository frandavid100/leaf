use serde_json::json;
use wordcraft_doc::{Document, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    formatting::{self, Format},
    saving::{self, OnDisk},
    selection,
};

#[test]
fn edited_formatted_documents_reopen_as_docx_and_odt() {
    let dir = std::env::temp_dir().join(format!("wordcraft-save-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for ext in ["docx", "odt"] {
        let mut s = Session::new(Document::from_text("Hola ñáé"));
        selection::select_all(&mut s).unwrap();
        formatting::apply(&mut s, Format::Bold).unwrap();
        formatting::apply(&mut s, Format::FontSize(18)).unwrap();
        formatting::apply(&mut s, Format::AlignCenter).unwrap();
        let path = dir.join(format!("copia.{ext}"));
        saving::save(&mut s, &path).unwrap();
        assert!(!s.dirty);
        let mut reopened = wordcraft_gnome::open_document(&path).unwrap();
        assert_eq!(reopened.doc.plain_text(StoryRef::Body), "Hola ñáé");
        selection::select_all(&mut reopened).unwrap();
        let state = reopened.run("format.state", &json!({})).unwrap();
        assert_eq!(state["bold"], true);
        assert_eq!(state["size"], 18.0);
        let para = reopened.doc.para_at(&reopened.sel.focus).unwrap();
        assert_eq!(
            reopened.doc.styles.resolve_para(&para.props).align,
            wordcraft_doc::props::Align::Center
        );
        assert!(!reopened.layout().pages.is_empty());
        // A subsequent save must update the same copy.
        reopened
            .run("text.insert", &json!({"text":"Segunda versión"}))
            .unwrap();
        saving::save(&mut reopened, &path).unwrap();
        let again = wordcraft_gnome::open_document(&path).unwrap();
        assert_eq!(again.doc.plain_text(StoryRef::Body), "Segunda versión");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn failed_save_does_not_clear_pending_changes_or_change_the_path() {
    let mut s = Session::new(Document::from_text("Original"));
    s.run("text.insert", &json!({"text":"Cambio"})).unwrap();
    let previous = s.path.clone();
    let dir = std::env::temp_dir().join(format!("missing-wordcraft-{}", std::process::id()));
    assert!(saving::save(&mut s, &dir.join("missing/copy.docx")).is_err());
    assert!(s.dirty);
    assert_eq!(s.path, previous);
    assert!(saving::save(&mut s, std::path::Path::new("unexpected.pdf")).is_err());
}

#[test]
fn only_a_refused_destination_offers_another_one() {
    let denied = if cfg!(windows) { 5 } else { 13 };
    let error = |code| {
        let error = std::io::Error::from_raw_os_error(code);
        format!("/run/user/1000/doc/3LxSbY/file.docx: {error}")
    };
    assert!(saving::write_denied(&error(denied)));
    // The engine adds advice after the system error when the folder refuses new files.
    assert!(saving::write_denied(&format!(
        "{}. Use Save As to save the document in another folder.",
        error(denied)
    )));
    assert!(!saving::write_denied(&error(2)));
    assert!(!saving::write_denied("Use a .docx or .odt extension"));
}

/// A write that stops halfway, as on a full disk, leaves the file that was there: a document
/// being saved, and one an export replaces. The test runs itself again with a limit on the size
/// of the files it writes, which stops them the same way.
#[cfg(target_os = "linux")]
#[test]
fn a_write_that_does_not_fit_leaves_the_file_as_it_was() {
    const FOLDER: &str = "LEAF_FULL_DISK_TEST";
    const OLD: &[u8] = b"The file that was there";
    if let Some(folder) = std::env::var_os(FOLDER).map(std::path::PathBuf::from) {
        let mut session = wordcraft_gnome::sample_session();
        for name in ["old.docx", "old.odt"] {
            let path = folder.join(name);
            std::fs::write(&path, OLD).unwrap();
            assert!(wordcraft_gnome::saving::save(&mut session, &path).is_err());
        }
        let path = folder.join("old.pdf");
        std::fs::write(&path, OLD).unwrap();
        assert!(wordcraft_gnome::saving::replace_file(&path, &[7; 9000]).is_err());
        return;
    }
    let folder = wordcraft_gnome::private_folder::PrivateFolder::new().unwrap();
    let limited = std::process::Command::new("sh")
        .args(["-c", "trap '' XFSZ; ulimit -f 1; exec \"$0\" \"$@\""])
        .arg(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "a_write_that_does_not_fit_leaves_the_file_as_it_was",
        ])
        .env(FOLDER, folder.path())
        .output()
        .unwrap();
    assert!(limited.status.success(), "{limited:?}");
    for name in ["old.docx", "old.odt", "old.pdf"] {
        assert_eq!(
            std::fs::read(folder.path().join(name)).unwrap(),
            OLD,
            "{name}"
        );
    }
    let left = std::fs::read_dir(folder.path()).unwrap().count();
    assert_eq!(left, 3, "no half-written file stays");
}

/// Every way of writing goes into the file a link leads to, in another folder, and keeps the link.
#[cfg(unix)]
#[test]
fn saving_through_a_link_keeps_the_link() {
    let folder = wordcraft_gnome::private_folder::PrivateFolder::new().unwrap();
    let real = folder.path().join("real");
    std::fs::create_dir(&real).unwrap();
    for name in ["a.docx", "a.odt", "a.rtf", "a.md", "a.html", "a.pdf"] {
        let (file, link) = (real.join(name), folder.path().join(name));
        std::fs::write(&file, "old").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        let mut session = Session::new(Document::from_text("new"));
        match name {
            "a.html" => saving::export(&session, &link),
            "a.pdf" => saving::replace_file(&link, b"new"),
            _ => saving::save(&mut session, &link),
        }
        .unwrap();
        assert_eq!(std::fs::read_link(&link).unwrap(), file, "{name}");
        assert_ne!(std::fs::read(&file).unwrap(), b"old", "{name}");
        if name == "a.docx" {
            // Nothing changed since, so automatic saving doesn't take it for another program's.
            saving::save_unattended(&mut session, &link).unwrap();
        }
    }
    assert_eq!(std::fs::read_dir(&real).unwrap().count(), 6);
}

/// A document in a file, and another program's version of that file.
fn shared(name: &str) -> (std::path::PathBuf, Session, impl Fn(&str)) {
    let dir = std::env::temp_dir().join(format!("leaf-disk-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let theirs = path.clone();
    let write = move |text: &str| {
        saving::save(&mut Session::new(Document::from_text(text)), &theirs).unwrap();
    };
    write("Original");
    let session = wordcraft_gnome::open_document(&path).unwrap();
    (path, session, write)
}

fn body(path: &std::path::Path) -> String {
    let session = wordcraft_gnome::open_document(path).unwrap();
    session.doc.plain_text(StoryRef::Body).trim_end().to_owned()
}

#[test]
fn an_unattended_save_leaves_what_another_program_wrote() {
    for name in ["a.docx", "a.odt", "a.md", "a.rtf"] {
        let (path, mut s, write) = shared(name);
        let type_in = |s: &mut Session, text: &str| {
            s.run("text.insert", &json!({"text": text})).unwrap();
        };
        assert_eq!(saving::on_disk(&s, &path), OnDisk::Same, "{name}");
        type_in(&mut s, "Mine ");
        saving::save_unattended(&mut s, &path).unwrap();
        assert_eq!(body(&path), "Mine Original", "{name}");
        assert_eq!(saving::on_disk(&s, &path), OnDisk::Same, "{name}");

        write("Written by another program");
        type_in(&mut s, "later ");
        assert_eq!(saving::on_disk(&s, &path), OnDisk::Changed, "{name}");
        assert!(saving::save_unattended(&mut s, &path).is_err());
        assert_eq!(body(&path), "Written by another program", "{name}");
        assert!(s.dirty);

        // The user can still save, and that is the file from then on.
        saving::save(&mut s, &path).unwrap();
        assert_eq!(body(&path), "Mine later Original", "{name}");
        type_in(&mut s, "again ");
        saving::save_unattended(&mut s, &path).unwrap();
        assert_eq!(body(&path), "Mine later again Original", "{name}");

        // A file that was moved or deleted is not put back.
        std::fs::remove_file(&path).unwrap();
        type_in(&mut s, "end ");
        assert_eq!(saving::on_disk(&s, &path), OnDisk::Gone, "{name}");
        assert!(saving::save_unattended(&mut s, &path).is_err());
        assert!(!path.exists() && s.dirty, "{name}");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}

/// Automatic saving goes on in the new file after Save As, in every format.
#[test]
fn an_unattended_save_follows_the_document_to_another_file() {
    let (path, mut s, _) = shared("start.docx");
    for name in ["b.md", "b.rtf", "b.odt", "b.docx"] {
        let other = path.with_file_name(name);
        s.run("text.insert", &json!({"text": "x"})).unwrap();
        saving::save(&mut s, &other).unwrap();
        assert!(!s.dirty, "{name}");
        s.run("text.insert", &json!({"text": "y"})).unwrap();
        saving::save_unattended(&mut s, &other).unwrap();
        assert!(!s.dirty && body(&other).contains("xy"), "{name}");
    }
    assert_eq!(body(&path), "Original");
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}
