//! Fill in a protected form with the pointer and the keyboard, and lift its protection.
use super::*;
use serde_json::json;
use wordcraft_doc::{Document, StoryRef, para::InlineObject};
use wordcraft_gnome::forms::{self, Kind};

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        glib::timeout_future(std::time::Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {what}");
}
fn kinds(ui: &Ui) -> Vec<Kind> {
    let current = ui.current.borrow();
    let session = &current.as_ref().unwrap().session;
    let fields = forms::fields(&session.doc);
    fields.into_iter().map(|f| f.kind).collect()
}
fn older(instruction: &str, data: &str, result: &str) -> InlineObject {
    InlineObject::Field {
        instr: instruction.into(),
        result: result.into(),
        locked: false,
        dirty: false,
        code: false,
        form: format!(r#"<w:ffData><w:name w:val="{instruction}"/><w:enabled/>{data}</w:ffData>"#),
    }
}

/// Three fields as older forms have them, then three content controls.
fn form() -> Session {
    let mut s = Session::new(Document::from_text(
        "Name: \nAgree: \nCity: \nMember: \nSize: \nDay: \nThis line can't be changed.",
    ));
    let end = |s: &Session, line: usize| {
        let start = Pos::body(line, 0);
        Pos::body(line, s.doc.para_at(&start).unwrap().text.len())
    };
    for (line, object) in [
        older("FORMTEXT", "<w:textInput/>", &"\u{2002}".repeat(5)),
        older("FORMCHECKBOX", "<w:checkBox><w:sizeAuto/></w:checkBox>", ""),
        older(
            "FORMDROPDOWN",
            r#"<w:ddList><w:listEntry w:val="Vigo"/><w:listEntry w:val="Lugo"/><w:listEntry w:val="Ourense"/></w:ddList>"#,
            "",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let at = end(&s, line);
        s.doc
            .insert_object(&at, object, &Default::default())
            .unwrap();
    }
    for (line, id, args) in [
        (3, "developer.checkBox", json!({"title": "Member"})),
        (
            4,
            "developer.dropDown",
            json!({"title": "Size", "items": ["Small", "Medium", "Large"]}),
        ),
        (
            5,
            "developer.datePicker",
            json!({"title": "Day", "format": "d MMMM yyyy"}),
        ),
    ] {
        let at = end(&s, line);
        selection::set_caret(&mut s, &at, false).unwrap();
        s.run(id, &args).unwrap();
    }
    s.run(
        "review.restrict",
        &json!({"mode": "forms", "password": "river"}),
    )
    .unwrap();
    selection::set_caret(&mut s, &Pos::body(0, 0), false).unwrap();
    s
}

/// Print where a field is in the window, for the script to click on it.
fn point(ui: &Rc<Ui>, window: &ApplicationWindow, name: &str, index: usize) {
    let field = {
        let current = ui.current.borrow();
        forms::fields(&current.as_ref().unwrap().session.doc)[index].clone()
    };
    let r = crate::gnome::forms::on_canvas(ui, &field).expect("the field is on the page");
    let point = gtk::graphene::Point::new(
        r.x() as f32 + r.width() as f32 / 2.,
        r.y() as f32 + r.height() as f32 / 2.,
    );
    let at = ui.document_box.compute_point(window, &point).unwrap();
    // The window's shadow is part of its X11 surface.
    let (dx, dy) = window.surface_transform();
    let scale = f64::from(window.scale_factor());
    eprintln!(
        "FORMS53_POINT {name} {} {}",
        ((f64::from(at.x()) + dx) * scale) as i32,
        ((f64::from(at.y()) + dy) * scale) as i32
    );
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        opened(&ui, form(), "Form");
        refresh_selection(&ui);
        window.set_title(Some("Leaf Forms53"));
        window.present();
        glib::timeout_future(std::time::Duration::from_millis(1200)).await;
        let banner = find_widget(&ui.stack, "restriction-banner")
            .and_downcast::<adw::Banner>()
            .unwrap();
        assert!(banner.is_revealed());
        let text = |text: &str| Kind::Entry {
            value: text.into(),
            max: None,
        };
        ui.document_box.grab_focus();

        // The keyboard: Tab opens the first field, Tab and Space go on to the next.
        eprintln!("FORMS53_READY entry");
        until("the name", || kinds(&ui)[0] == text("Ana")).await;
        until("the first box", || {
            kinds(&ui)[1] == Kind::CheckBox { checked: true }
        })
        .await;

        // The pointer: a list, a box and a date.
        point(&ui, &window, "city", 2);
        let chosen = |index: usize, item| matches!(&kinds(&ui)[index], Kind::List { chosen, .. } if *chosen == Some(item));
        until("the city", || chosen(2, 2)).await;
        point(&ui, &window, "member", 3);
        until("the second box", || {
            kinds(&ui)[3] == Kind::CheckBox { checked: true }
        })
        .await;
        point(&ui, &window, "size", 4);
        until("the size", || chosen(4, 1)).await;
        point(&ui, &window, "day", 5);
        until("the day", || {
            matches!(kinds(&ui)[5], Kind::Date { value: Some(_) })
        })
        .await;
        eprintln!("FORMS53_READY filled");

        // Typing elsewhere changes nothing until the restriction is lifted.
        let line = |ui: &Ui| {
            let current = ui.current.borrow();
            let session = &current.as_ref().unwrap().session;
            session.doc.plain_text(StoryRef::Body)
        };
        {
            let mut current = ui.current.borrow_mut();
            let session = &mut current.as_mut().unwrap().session;
            selection::set_caret(session, &Pos::body(6, 0), false).unwrap();
        }
        refresh_selection(&ui);
        ui.document_box.grab_focus();
        let before = line(&ui);
        eprintln!("FORMS53_READY refused");
        glib::timeout_future(std::time::Duration::from_millis(1800)).await;
        assert_eq!(line(&ui), before);
        banner.emit_by_name::<()>("button-clicked", &[]);
        until("the question", || {
            window
                .visible_dialog()
                .is_some_and(|d| d.widget_name() == "allow-editing")
        })
        .await;
        glib::timeout_future(std::time::Duration::from_millis(900)).await;
        eprintln!("FORMS53_READY password");
        until("the protection to go", || !banner.is_revealed()).await;
        glib::timeout_future(std::time::Duration::from_millis(900)).await;
        eprintln!("FORMS53_READY free");
        until("the new text", || line(&ui).contains("Now This line")).await;
        eprintln!("FORMS53_UI_OK");
        std::process::exit(0);
    });
}
