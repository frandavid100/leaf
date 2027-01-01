//! Lists of figures and of tables: inserting them from the panel and changing what they show.
use super::*;
use wordcraft_doc::StoryRef;

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        glib::timeout_future(std::time::Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {what}");
}
async fn pause(milliseconds: u64) {
    glib::timeout_future(std::time::Duration::from_millis(milliseconds)).await;
}
async fn ready(step: &str) {
    pause(700).await;
    eprintln!("LISTS03_READY {step}");
    pause(1500).await;
}
fn run(ui: &Rc<Ui>, command: &str, args: serde_json::Value) {
    assert!(tools_change(ui, |s| {
        s.run(command, &args).map(|_| ()).map_err(|e| e.to_string())
    }));
}
fn body(ui: &Rc<Ui>) -> String {
    let current = ui.current.borrow();
    let doc = &current.as_ref().unwrap().session.doc;
    doc.plain_text(StoryRef::Body)
}
fn button(panel: &elements::ElementsPanel, name: &str) -> gtk::Button {
    find_widget(&panel.pop, name)
        .and_downcast::<gtk::Button>()
        .unwrap_or_else(|| panic!("no button {name}"))
}

pub(in crate::gnome) fn start(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        opened(
            &ui,
            wordcraft_gnome::proofing_defaults::new_document(),
            "Lists",
        );
        window.present();
        fit_width(&ui);
        pause(400).await;
        let panel = ui.elements.borrow().as_ref().unwrap().clone();
        panel.show("toc");
        pause(300).await;
        for name in ["elements-insert-figures", "elements-insert-tables"] {
            assert!(
                !button(&panel, name).is_sensitive(),
                "{name} without titles"
            );
        }
        panel.pop.popdown();

        let titles = [
            ("El horno de la plaza", true),
            ("Hogazas vendidas cada mes", false),
            ("La panadería en 1920", true),
        ];
        for (text, figure) in titles {
            use wordcraft_gnome::caption_lists::{Kind, label_for};
            let kind = if figure { Kind::Figures } else { Kind::Tables };
            let label = label_for(&ui.current.borrow().as_ref().unwrap().session, kind);
            run(&ui, "caret.docEnd", serde_json::json!({}));
            run(
                &ui,
                "references.caption",
                serde_json::json!({"label": label, "text": text}),
            );
        }
        for name in ["elements-insert-tables", "elements-insert-figures"] {
            run(&ui, "caret.docStart", serde_json::json!({}));
            pause(300).await;
            panel.show("toc");
            if name == "elements-insert-tables" {
                ready("insert").await;
            }
            assert!(button(&panel, name).is_sensitive(), "{name} greyed");
            button(&panel, name).emit_clicked();
            pause(500).await;
        }
        let pages = |text: &str| text.lines().filter(|line| line.ends_with("\t1")).count();
        until("both lists", || pages(&body(&ui)) == 3).await;
        ready("lists").await;

        // The caret in a list: the panel changes what it shows.
        run(
            &ui,
            "caret.set",
            serde_json::json!({"pos": {"block": 1, "off": 3}}),
        );
        pause(300).await;
        panel.show("toc");
        ready("options").await;
        let mut first = None;
        insert48_checks::find_all(panel.pop.upcast_ref(), &mut |widget| {
            if let Some(check) = widget.downcast_ref::<gtk::CheckButton>()
                && widget.is_mapped()
                && first.is_none()
            {
                first = Some(check.clone());
            }
        });
        first.expect("the options of the list").set_active(false);
        button(&panel, "elements-toc-apply").emit_clicked();
        until("the titles without their label", || {
            body(&ui)
                .lines()
                .any(|line| line == "El horno de la plaza\t1")
        })
        .await;
        panel.pop.popdown();
        ready("changed").await;
        eprintln!("LISTS03_UI_OK");
        std::process::exit(0);
    });
}
