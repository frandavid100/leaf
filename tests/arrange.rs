//! Several images and shapes selected together: their order, groups, moves and deletion.
use serde_json::json;
use wordcraft_doc::{Document, Pos, StoryRef, para::InlineObject};
use wordcraft_engine::{Session, layout::Placed};
use wordcraft_gnome::{drawings, editing, selection};

/// Three shapes that overlap, each one wider than the last.
fn shapes() -> Session {
    let mut s = Session::new(Document::from_text("one\ntwo\nthree\nfour"));
    for (i, (x, y)) in [(100., 200.), (150., 220.), (180., 180.)]
        .into_iter()
        .enumerate()
    {
        let start = s.doc.start_of(StoryRef::Body);
        selection::set_caret(&mut s, &start, false).unwrap();
        drawings::insert_shape(&mut s, "rectangle").unwrap();
        s.run("arrange.wrap", &json!({"wrap": "inFrontOfText"}))
            .unwrap();
        let bounds = json!({"page": 0, "x": x, "y": y, "width": 100 + i, "height": 60});
        s.run("arrange.bounds", &bounds).unwrap();
    }
    s
}

/// What floats on the first page, bottom first: its place in the document, width and left side.
fn drawn(s: &mut Session) -> Vec<(Pos, i32, f32)> {
    let layout = s.layout();
    let items = layout.pages[0].items.iter();
    let objects = items.filter_map(|item| match item {
        Placed::Object {
            rect, path, off, ..
        } => {
            let pos = Pos {
                story: StoryRef::Body,
                path: path.clone(),
                off: *off,
            };
            Some((pos, rect.w.round() as i32, rect.x))
        }
        _ => None,
    });
    objects.collect()
}

fn widths(s: &mut Session) -> Vec<i32> {
    drawn(s).into_iter().map(|(_, width, _)| width).collect()
}

fn at(s: &mut Session, width: i32) -> Pos {
    let all = drawn(s);
    all.into_iter().find(|(_, w, _)| *w == width).unwrap().0
}

#[test]
fn objects_are_added_to_the_selection_and_taken_out() {
    let mut s = shapes();
    for (i, width) in [100, 101, 102].into_iter().enumerate() {
        let pos = at(&mut s, width);
        if i == 0 {
            drawings::select(&mut s, &pos).unwrap();
        } else {
            drawings::toggle(&mut s, &pos).unwrap();
        }
        assert_eq!(drawings::picked(&s).len(), i + 1);
    }
    // The first one too: another takes its place.
    let first = at(&mut s, 100);
    drawings::toggle(&mut s, &first).unwrap();
    assert!(drawings::several(&s) && !drawings::picked(&s).contains(&first));
    let last = at(&mut s, 102);
    drawings::select(&mut s, &last).unwrap();
    drawings::toggle(&mut s, &last).unwrap();
    assert_eq!(drawings::picked(&s), [last], "the last one stays");
}

#[test]
fn a_selected_object_goes_over_the_others() {
    let mut s = shapes();
    let start = widths(&mut s);
    let bottom = at(&mut s, start[0]);
    drawings::select(&mut s, &bottom).unwrap();
    let state = drawings::arrange_state(&mut s);
    assert!(state.up && !state.down && !state.group && !state.ungroup);
    drawings::order(&mut s, "front").unwrap();
    assert_eq!(widths(&mut s), [start[1], start[2], start[0]]);
    let state = drawings::arrange_state(&mut s);
    assert!(!state.up && state.down);
    drawings::order(&mut s, "backward").unwrap();
    assert_eq!(widths(&mut s), [start[1], start[0], start[2]]);
}

#[test]
fn several_move_and_are_deleted_as_one_step() {
    let mut s = shapes();
    let before = drawn(&mut s);
    let objects = [at(&mut s, 100), at(&mut s, 102)];
    drawings::pick(&mut s, &objects).unwrap();
    drawings::move_by(&mut s, 30., 0.).unwrap();
    for ((_, width, old), (_, _, new)) in before.iter().zip(drawn(&mut s)) {
        let moved = if *width == 101 { 0. } else { 30. };
        assert!((new - old - moved).abs() < 0.5, "{width}: {old} {new}");
    }
    assert!(drawings::several(&s));
    editing::apply(&mut s, editing::Edit::Delete).unwrap();
    assert_eq!(widths(&mut s), [101]);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(drawn(&mut s).len(), 3);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(drawn(&mut s), before);
}

#[test]
fn a_group_is_selected_as_one_and_taken_apart() {
    let mut s = shapes();
    let start = widths(&mut s);
    let objects = [at(&mut s, 100), at(&mut s, 101)];
    drawings::pick(&mut s, &objects).unwrap();
    assert!(drawings::arrange_state(&mut s).group);
    drawings::group(&mut s).unwrap();
    let (pos, object) = drawings::shape(&s).unwrap();
    assert!(matches!(object, InlineObject::Group { .. }));
    let layout = s.layout();
    let hit = drawings::at(&s, &layout, 0, (105., 205.), drawings::BORDER);
    assert_eq!(hit, Some(pos));
    assert!(drawings::arrange_state(&mut s).ungroup);
    drawings::ungroup(&mut s).unwrap();
    let mut again = widths(&mut s);
    again.sort();
    let mut start = start;
    start.sort();
    assert_eq!(again, start);
    assert!(drawings::several(&s));
}

#[test]
fn what_cannot_be_grouped_says_why_and_stays() {
    let mut s = shapes();
    let inline = at(&mut s, 100);
    drawings::select(&mut s, &inline).unwrap();
    s.run("arrange.wrap", &json!({"wrap": "inline"})).unwrap();
    let (inline, _) = drawings::shape(&s).unwrap();
    let other = at(&mut s, 101);
    drawings::pick(&mut s, &[inline, other]).unwrap();
    assert!(drawings::group(&mut s).is_err());
    assert_eq!(drawn(&mut s).len(), 3);
    assert!(drawings::several(&s), "they are still selected");
}

#[test]
fn several_are_cut_and_pasted_together() {
    let mut s = shapes();
    let start = widths(&mut s);
    let objects = [at(&mut s, 100), at(&mut s, 102)];
    drawings::pick(&mut s, &objects).unwrap();
    // As the window does it: what is copied must be all that is then deleted.
    s.run("edit.copy", &json!({})).unwrap();
    editing::apply(&mut s, editing::Edit::Delete).unwrap();
    assert_eq!(widths(&mut s), [101]);
    s.run("edit.paste", &json!({})).unwrap();
    let mut now = widths(&mut s);
    now.sort();
    let mut start = start;
    start.sort();
    assert_eq!(now, start);
}
