//! A chart inserted, seen, changed, resized and deleted with the real dialog.
use super::*;
use wordcraft_doc::chart::{ChartType, LegendPos};
use wordcraft_gnome::charts;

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
fn act(window: &ApplicationWindow, name: &str) {
    gio::prelude::ActionGroupExt::activate_action(window, name, None);
}
fn current(ui: &Ui) -> Option<charts::Chart> {
    charts::current(&ui.current.borrow().as_ref()?.session)
}
fn named<T: IsA<gtk::Widget>>(root: &impl IsA<gtk::Widget>, name: &str) -> T {
    find_widget(root, name)
        .and_then(|w| w.downcast().ok())
        .unwrap_or_else(|| panic!("no {name}"))
}
async fn dialog(window: &ApplicationWindow) -> adw::Dialog {
    let open = || {
        window
            .visible_dialog()
            .filter(|d| d.widget_name() == "chart-dialog")
    };
    until("the chart dialog", || open().is_some()).await;
    let dialog = open().unwrap();
    let picture: gtk::Picture = named(&dialog, "chart-preview");
    until("the preview", || picture.paintable().is_some()).await;
    pause(500).await;
    dialog
}
/// A menu closes when one of its entries is pressed.
fn close_menus(window: &ApplicationWindow) {
    fn walk(widget: &gtk::Widget) {
        if let Some(menu) = widget.downcast_ref::<gtk::Popover>() {
            menu.popdown();
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            walk(&widget);
            child = widget.next_sibling();
        }
    }
    walk(window.upcast_ref());
}
/// Let the script take a picture of the window.
async fn shot(name: &str) {
    eprintln!("CHARTS03_SHOT {name}");
    if std::env::var_os("LEAF48_SHOTS").is_some() {
        pause(1800).await;
    }
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        // The pictures are for a person who reads Spanish.
        let shots = std::env::var_os("LEAF48_SHOTS").is_some();
        let say = |english: &'static str, spanish: &'static str| {
            if shots { spanish } else { english }
        };
        let line = say(
            "Once upon a time there was a small printing house near the river. ",
            "Las ventas de la librería han crecido durante todo el año, sobre todo en verano. ",
        );
        let text = vec![line.repeat(4); 4].join("\n");
        opened(
            &ui,
            Session::new(wordcraft_doc::Document::from_text(&text)),
            say("Charts", "Ventas"),
        );
        window.set_title(Some("Leaf Charts03"));
        if shots {
            window.set_default_size(1180, 880);
        }
        window.present();
        pause(500).await;

        act(&window, "insert-chart");
        let open = dialog(&window).await;
        let apply: gtk::Button = named(&open, "chart-apply");
        let cell = |row: usize, column: usize| -> gtk::Entry {
            named(&open, &format!("chart-cell-{row}-{column}"))
        };
        assert!(apply.is_sensitive());
        shot("chart-insert").await;
        cell(1, 1).set_text("many");
        assert!(!apply.is_sensitive() && cell(1, 1).has_css_class("error"));
        shot("chart-wrong").await;
        cell(1, 1).set_text("6.5");
        assert!(apply.is_sensitive() && !cell(1, 1).has_css_class("error"));
        // Writing in the last row and column makes room for more.
        cell(0, 3).set_text(say("More", "Revistas"));
        cell(1, 3).set_text("3");
        cell(5, 0).set_text(say("Later", "Otoño"));
        cell(5, 1).set_text("7");
        assert!(find_widget(&open, "chart-cell-6-4").is_some());
        named::<adw::EntryRow>(&open, "chart-title").set_text(say("Sales", "Ventas"));
        if shots {
            let names = ["Enero", "Febrero", "Marzo", "Abril"];
            for (row, name) in names.iter().enumerate() {
                cell(row + 1, 0).set_text(name);
            }
            cell(5, 0).set_text("Mayo");
            cell(0, 1).set_text("Novela");
            cell(0, 2).set_text("Poesía");
            for (row, value) in ["3", "3,5", "4", "3,8", "4,6"].iter().enumerate() {
                cell(row + 1, 3).set_text(value);
            }
            cell(5, 2).set_text("3,9");
            pause(500).await;
            shot("chart-data").await;
        }
        pause(400).await;
        apply.emit_clicked();
        until("the chart", || current(&ui).is_some()).await;
        let chart = current(&ui).unwrap();
        assert_eq!(chart.title.as_deref(), Some(say("Sales", "Ventas")));
        assert_eq!((chart.series.len(), chart.categories.len()), (3, 5));
        assert_eq!(chart.series[0].values[0], Some(6.5));
        if !shots {
            assert_eq!(chart.series[2].values, [Some(3.), None, None, None, None]);
        }
        pause(700).await;
        shot("chart-in-page").await;

        act(&window, "elements-chart");
        pause(900).await;
        shot("chart-menu").await;
        close_menus(&window);
        act(&window, "chart-edit");
        let open = dialog(&window).await;
        named::<adw::ComboRow>(&open, "chart-type").set_selected(
            charts::TYPES
                .iter()
                .position(|k| *k == ChartType::Line)
                .unwrap() as u32,
        );
        named::<adw::ComboRow>(&open, "chart-legend").set_selected(4);
        named::<adw::SwitchRow>(&open, "chart-labels").set_active(true);
        // The colors of a series go with it when the one before is deleted.
        let first: gtk::Entry = named(&open, "chart-cell-1-1");
        first
            .activate_action("chart.column-delete", None)
            .expect("the action of a cell");
        pause(500).await;
        shot("chart-edit").await;
        named::<gtk::Button>(&open, "chart-apply").emit_clicked();
        until("the line chart", || {
            current(&ui).is_some_and(|c| c.kind == Some(ChartType::Line))
        })
        .await;
        let chart = current(&ui).unwrap();
        assert_eq!(chart.series.len(), 2);
        assert_eq!(chart.legend, Some(LegendPos::Right));
        assert!(chart.labels);
        pause(700).await;
        shot("chart-changed").await;

        act(&window, "undo");
        until("one undo step", || {
            ui.current.borrow().as_ref().is_some_and(|d| {
                d.session.doc.body.iter().filter_map(|b| b.as_para()).any(|p| {
                    p.objects.iter().any(|o| {
                        matches!(o, wordcraft_doc::para::InlineObject::Graphic { graphic, .. }
                            if graphic.chart.as_ref().is_some_and(|c| c.kind == ChartType::Column && c.series.len() == 3))
                    })
                })
            })
        })
        .await;
        act(&window, "chart-position");
        until("the size", || {
            window
                .visible_dialog()
                .is_some_and(|d| d.widget_name() == "shape-options")
        })
        .await;
        pause(600).await;
        shot("chart-position").await;
        let open = window.visible_dialog().unwrap();
        named::<adw::SpinRow>(&open, "shape-width").set_value(5.);
        named::<adw::ComboRow>(&open, "shape-wrap").set_selected(1);
        open.close();
        pause(900).await;
        shot("chart-floating").await;
        act(&window, "chart-delete");
        pause(300).await;
        assert!(current(&ui).is_none());

        // A chart made by another program: what is not asked for stays.
        let document = include_bytes!("../../../tests/fixtures/charts/combined.docx");
        let path = std::env::temp_dir().join(format!("leaf-charts03-{}.docx", std::process::id()));
        std::fs::write(&path, document).unwrap();
        opened(
            &ui,
            wordcraft_gnome::open_document(&path).unwrap(),
            "Combined",
        );
        std::fs::remove_file(&path).unwrap();
        pause(500).await;
        act(&window, "select-all");
        if let Some(d) = ui.current.borrow_mut().as_mut() {
            let mut at = d.session.doc.start_of(wordcraft_doc::StoryRef::Body);
            at.path = wordcraft_doc::Path::top(1);
            wordcraft_gnome::drawings::select(&mut d.session, &at).unwrap();
        }
        until("the other chart", || current(&ui).is_some()).await;
        let old = current(&ui).unwrap();
        act(&window, "chart-edit");
        let open = dialog(&window).await;
        let kinds: adw::ComboRow = named(&open, "chart-type");
        assert_eq!(kinds.selected(), 0);
        assert_eq!(
            kinds.model().unwrap().n_items() as usize,
            charts::TYPES.len() + 1
        );
        named::<gtk::Entry>(&open, "chart-cell-2-2").set_text("450");
        named::<adw::EntryRow>(&open, "chart-title").set_text(say("Changed", "Visitas y ventas"));
        pause(500).await;
        shot("chart-other-edit").await;
        named::<gtk::Button>(&open, "chart-apply").emit_clicked();
        until("the changed chart", || {
            current(&ui).is_some_and(|c| c.title != old.title)
        })
        .await;
        let chart = current(&ui).unwrap();
        assert_eq!(chart.kind, None);
        assert_eq!(chart.series[1].values[1], Some(450.));
        assert_eq!(chart.series[0], old.series[0]);
        pause(700).await;
        shot("chart-other-changed").await;
        eprintln!("CHARTS03_UI_OK");
        std::process::exit(0);
    });
}
