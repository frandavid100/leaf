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
fn three_placements_migrate_switches_and_keep_order_without_duplicates() {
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
            ("table".into(), Pinned),
            ("image".into(), More),
            ("toc".into(), Adaptive),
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
fn size_and_color_are_shown_by_default_and_saved_toolbars_keep_their_choice() {
    use wordcraft_gnome::toolbar::{Placement::*, placements, yields_space};
    let shown = |saved| {
        placements("text", &saved)
            .into_iter()
            .filter(|(_, mode)| *mode != More)
            .map(|(id, _)| id)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        shown(json!(null)),
        ["bold", "italic", "underline", "size", "ink"]
    );
    let saved = json!([
        {"id":"size","placement":"more"},
        {"id":"ink","placement":"more"}
    ]);
    assert_eq!(shown(saved), ["bold", "italic", "underline"]);
    assert!(yields_space("text", "size") && !yields_space("text", "bold"));
}
