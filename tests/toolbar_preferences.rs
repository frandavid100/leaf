use serde_json::json;
use wordcraft_gnome::toolbar::normalize;
#[test]
fn reordered_disabled_controls_survive_normalization_and_unknown_ids_do_not_duplicate_actions() {
    let saved = json!([
        {"id":"table","visible":true}, {"id":"image","visible":false},
        {"id":"table","visible":false}, {"id":"removed-command","visible":true}
    ]);
    let order = normalize("elements", &saved);
    assert_eq!(
        &order[..2],
        &[("table".to_owned(), true), ("image".to_owned(), false)]
    );
    assert_eq!(order.iter().filter(|(id, _)| id == "table").count(), 1);
    assert!(!order.iter().any(|(id, _)| id == "removed-command"));
    let saved = serde_json::Value::Array(
        order
            .iter()
            .map(|(id, on)| json!({"id":id,"visible":on}))
            .collect(),
    );
    assert_eq!(normalize("elements", &saved), order);
    for group in ["paragraph", "text", "elements"] {
        let off = serde_json::Value::Array(
            normalize(group, &json!(null))
                .iter()
                .map(|(id, _)| json!({"id":id,"visible":false}))
                .collect(),
        );
        assert!(normalize(group, &off).iter().all(|(_, on)| !on));
    }
}

#[test]
fn older_placements_migrate_and_keep_order_without_duplicates() {
    use wordcraft_gnome::toolbar::{Placement::*, placements};
    let saved = json!([
        {"id":"table","placement":"pinned"},
        {"id":"image","placement":"more","visible":true},
        {"id":"table","placement":"adaptive"},
        {"id":"toc","visible":true},
        {"id":"equation","visible":false},
        {"id":"removed","placement":"pinned"}
    ]);
    let modes = placements("elements", &saved);
    assert_eq!(
        &modes[..4],
        &[
            ("table".into(), Always),
            ("image".into(), More),
            ("toc".into(), IfRoom),
            ("equation".into(), More)
        ]
    );
    assert_eq!(
        modes.len(),
        wordcraft_gnome::toolbar::tools("elements").len()
    );
    let roundtrip = serde_json::Value::Array(
        modes
            .iter()
            .map(|(id, mode)| json!({"id":id,"placement":mode.key()}))
            .collect(),
    );
    assert_eq!(placements("elements", &roundtrip), modes);
    assert!(placements("unknown", &saved).is_empty());
}

#[test]
fn every_tool_has_one_of_three_placements_and_saved_toolbars_keep_theirs() {
    use wordcraft_gnome::toolbar::{Placement, Placement::*, placements};
    let with = |group, saved, mode: Placement| {
        placements(group, &saved)
            .into_iter()
            .filter(|(_, each)| *each == mode)
            .map(|(id, _)| id)
            .collect::<Vec<_>>()
    };
    let null = || json!(null);
    assert_eq!(
        with("text", null(), Always),
        ["bold", "italic", "underline"]
    );
    assert_eq!(with("paragraph", null(), Always), ["alignment", "list"]);
    assert_eq!(
        with("text", null(), IfRoom),
        ["size", "ink", "font", "highlight", "clear"]
    );
    assert_eq!(
        with("elements", null(), IfRoom),
        [
            "image", "table", "shape", "link", "comment", "breaks", "symbol", "note"
        ]
    );
    // The toolbar that Leaf had before, as someone who customized it saved it.
    let before = [
        "image", "table", "shape", "link", "comment", "note", "headers", "breaks", "symbol",
    ];
    let saved = json!(
        before
            .iter()
            .map(|id| {
                let more = ["headers", "symbol"].contains(id);
                json!({"id":id,"placement":if more { "more" } else { "adaptive" }})
            })
            .collect::<Vec<_>>()
    );
    let kept = placements("elements", &saved);
    assert!(kept.iter().map(|(id, _)| id).take(9).eq(before));
    assert_eq!(kept[8].1, More);
    let saved = json!([
        {"id":"size","placement":"pinned"},
        {"id":"bold","placement":"more"}
    ]);
    assert_eq!(with("text", saved, Always), ["size", "italic", "underline"]);
    for mode in Placement::ALL {
        assert_eq!(Placement::parse(mode.key()), Some(mode));
    }
}

#[test]
fn the_toolbar_brings_the_tools_of_the_selected_object_and_takes_none_away() {
    use wordcraft_gnome::toolbar::{Placement::*, Subject, for_subject, own_tools, placements};
    for group in ["text", "paragraph", "elements"] {
        let saved = placements(group, &json!(null));
        for subject in [Subject::Text, Subject::Table, Subject::Picture] {
            let now = for_subject(group, saved.clone(), subject);
            assert_eq!(now.len(), saved.len());
            for (id, mode) in &saved {
                let new = now.iter().find(|(key, _)| key == id).unwrap().1;
                let own = own_tools(subject).contains(&id.as_str());
                assert!(new == *mode || (own && new == IfRoom), "{id}");
            }
        }
    }
    let mut saved = placements("elements", &json!(null));
    saved
        .iter_mut()
        .find(|(id, _)| id == "image-crop")
        .unwrap()
        .1 = Always;
    let now = for_subject("elements", saved, Subject::Picture);
    assert_eq!(now[0], ("image".into(), IfRoom));
    assert_eq!(now[1], ("image-size".into(), IfRoom));
    assert!(now.contains(&("image-crop".into(), Always)));
}
