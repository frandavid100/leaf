//! Charts: their table of data, and creating, changing, placing and keeping them.
use serde_json::json;
use wordcraft_doc::{
    Document, StoryRef,
    chart::{ChartType, LegendPos},
    para::Wrap,
};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    charts::{self, Chart},
    drawings, open_document, saving,
};

fn run(s: &mut Session, command: &str) {
    s.run(command, &json!({})).unwrap();
}
fn rows(text: &str) -> Vec<Vec<String>> {
    charts::cells(text).unwrap()
}
/// A document with the chart of the example, selected.
fn with_example() -> Session {
    let mut s = Session::new(Document::from_text("before"));
    run(&mut s, "select.all");
    charts::insert(&mut s, &Chart::example()).unwrap();
    s
}
fn select_first(s: &mut Session) {
    let mut from = s.doc.start_of(StoryRef::Body);
    from.off = s.doc.para_at(&from).unwrap().object_offsets()[0];
    drawings::select(s, &from).unwrap();
}
/// What a person would compare of two charts.
fn plain(chart: &Chart) -> Chart {
    let mut chart = chart.clone();
    chart.series.iter_mut().for_each(|s| s.from = None);
    chart
}

#[test]
fn numbers_are_read_as_each_region_writes_them() {
    for (text, separator, value) in [
        ("6.5", '.', 6.5),
        ("6,5", ',', 6.5),
        ("6.5", ',', 6.5),
        ("1,234", '.', 1234.),
        ("1,234", ',', 1.234),
        ("1.234", ',', 1234.),
        ("0.125", ',', 0.125),
        ("1.234,5", '.', 1234.5),
        ("1,234,567", ',', 1234567.),
        ("-12 %", '.', -12.),
        ("−3", '.', -3.),
        ("1 234,5 €", ',', 1234.5),
        ("1e3", '.', 1000.),
    ] {
        assert_eq!(
            charts::number(text, separator),
            Ok(Some(value)),
            "{text} {separator}"
        );
    }
    assert_eq!(charts::number(" ", '.'), Ok(None));
    for text in ["many", "inf", "nan", "1/2", "-", "1.2.3,4,5"] {
        assert!(charts::number(text, '.').is_err(), "{text}");
    }
    assert_eq!(
        charts::number(&charts::show(1.234, ','), ','),
        Ok(Some(1.234))
    );
}

#[test]
fn a_table_leaves_out_what_is_empty_and_says_which_cell_is_wrong() {
    let mut chart = Chart::example();
    let table = rows("\tA\t\tB\none\t1\t\t\n\t\t\t\nthree\t\t\t3\n\t\t\t\n");
    chart
        .set_table(&table, &[Some(1), None, Some(0)], '.')
        .unwrap();
    // The empty row between others leaves its room.
    assert_eq!(chart.categories, ["one", "", "three"]);
    assert_eq!(chart.series.len(), 2);
    assert_eq!(chart.series[0].values, [Some(1.), None, None]);
    assert_eq!(chart.series[1].values, [None, None, Some(3.)]);
    assert_eq!(
        (chart.series[0].from, chart.series[1].from),
        (Some(1), Some(0))
    );
    let before = chart.clone();
    let wrong = rows("\tA\none\t1\ntwo\tmany");
    assert_eq!(chart.set_table(&wrong, &[], '.'), Err((2, 1)));
    assert_eq!(chart, before);
    chart.set_table(&rows("\t\n\t"), &[], '.').unwrap();
    assert!(!chart.has_data());
}

#[test]
fn every_type_is_inserted_kept_in_both_formats_and_still_editable() {
    let folder = std::env::temp_dir().join(format!("leaf-charts-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    for kind in charts::TYPES {
        let mut s = Session::new(Document::from_text("text"));
        let mut new = Chart::example();
        new.kind = kind;
        new.title = Some("Sales & <costs>".into());
        new.labels = true;
        if kind == ChartType::Scatter {
            new.categories = ["1", "2", "3.5", "8"].map(str::to_owned).to_vec();
        }
        charts::insert(&mut s, &new).unwrap();
        assert_eq!(plain(&charts::current(&s).unwrap()), new, "{kind:?}");
        for extension in ["docx", "odt"] {
            let path = folder.join(format!("{}.{extension}", kind.id()));
            saving::save(&mut s, &path).unwrap();
            let mut opened = open_document(&path).unwrap();
            select_first(&mut opened);
            let chart = charts::current(&opened).expect("still editable");
            assert_eq!(plain(&chart), new, "{kind:?} {extension}");
        }
        run(&mut s, "edit.undo");
        assert!(!s.doc.plain_text(StoryRef::Body).contains('\u{fffc}'));
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn changes_are_one_undo_step_and_only_what_changed() {
    let mut s = with_example();
    let old = charts::current(&s).unwrap();
    assert_eq!(charts::change(&mut s, &old), Ok(false));
    let mut new = old.clone();
    new.kind = ChartType::Line;
    new.title = Some("Title".into());
    new.legend = Some(LegendPos::Right);
    new.labels = true;
    new.series.remove(0);
    assert_eq!(charts::change(&mut s, &new), Ok(true));
    assert_eq!(plain(&charts::current(&s).unwrap()), plain(&new));
    run(&mut s, "edit.undo");
    select_first(&mut s);
    assert_eq!(charts::current(&s), Some(old));
}

#[test]
fn the_preview_shows_the_change_without_making_it() {
    let s = with_example();
    let old = charts::current(&s).unwrap();
    let mut new = old.clone();
    new.kind = ChartType::Pie;
    let before = charts::preview(&s, &old, false, 1.).unwrap();
    let after = charts::preview(&s, &new, false, 1.).unwrap();
    assert_eq!((before.width, before.height), (after.width, after.height));
    assert_ne!(before.rgba, after.rgba);
    assert_eq!(charts::current(&s), Some(old));
}

#[test]
fn size_and_place_are_kept_but_a_chart_does_not_turn() {
    let folder = std::env::temp_dir().join(format!("leaf-charts-place-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut s = with_example();
    let mut look = drawings::look(&s).unwrap();
    (look.width, look.height, look.wrap) = (200., 150., Wrap::Square);
    drawings::set_look(&mut s, &look).unwrap();
    for extension in ["docx", "odt"] {
        let path = folder.join(format!("chart.{extension}"));
        saving::save(&mut s, &path).unwrap();
        let mut opened = open_document(&path).unwrap();
        select_first(&mut opened);
        let kept = drawings::look(&opened).unwrap();
        assert!((kept.width - 200.).abs() < 0.5, "{extension}");
        assert!((kept.height - 150.).abs() < 0.5, "{extension}");
        assert_eq!(kept.wrap, Wrap::Square, "{extension}");
        assert!(charts::current(&opened).is_some(), "{extension}");
    }
    look.rotation = 30.;
    assert!(drawings::set_look(&mut s, &look).is_err());
    charts::delete(&mut s).unwrap();
    assert!(s.doc.plain_text(StoryRef::Body).contains("before"));
    std::fs::remove_dir_all(folder).unwrap();
}
