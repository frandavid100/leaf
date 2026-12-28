//! Controls that sort rows, calculate cells and convert between text and tables.
use super::*;
use wordcraft_gnome::table_data::{self, Calculation};

/// The commands of the "Calculate" menus.
pub(super) const CALCULATE: [(fn() -> &'static str, &str); 6] = [
    (|| wordcraft_gnome::t!("Sum"), "leaf.sum"),
    (|| wordcraft_gnome::t!("Average"), "leaf.average"),
    (|| wordcraft_gnome::t!("Count"), "leaf.count"),
    (|| wordcraft_gnome::t!("Maximum"), "leaf.maximum"),
    (|| wordcraft_gnome::t!("Minimum"), "leaf.minimum"),
    (
        || wordcraft_gnome::t!("Update Calculations"),
        "leaf.recalculate",
    ),
];

/// Run one of Leaf's own table commands. `None` when the engine must run it instead.
pub(super) fn run(s: &mut Session, command: &str) -> Option<Result<(), String>> {
    let calculation = match command {
        "leaf.sum" => Calculation::Sum,
        "leaf.average" => Calculation::Average,
        "leaf.count" => Calculation::Count,
        "leaf.maximum" => Calculation::Maximum,
        "leaf.minimum" => Calculation::Minimum,
        "leaf.recalculate" => return Some(wordcraft_gnome::references::update(s)),
        "leaf.toText" => return Some(table_data::to_text(s)),
        _ => return None,
    };
    Some(table_data::calculate(s, calculation))
}

pub(super) fn text_to_table(ui: &Rc<Ui>) {
    if tools_change(ui, table_data::from_text) {
        caret_ensure_visible(ui);
    }
    ui.document_box.grab_focus();
}

pub(super) fn show_sort(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    if !tools_change(ui, use_table_target) {
        return;
    }
    let target = match ui.current.borrow().as_ref() {
        Some(doc) => table_data::sort_target(&doc.session),
        None => None,
    };
    let Some(target) = target else { return };
    let dialog = preferences_dialog(wordcraft_gnome::t!("Sort Table"));
    dialog.set_search_enabled(false);
    dialog.set_widget_name("sort-table");
    let page = panel_page(&dialog, wordcraft_gnome::t!("Sort Table"));
    let group = panel_group(&page, "");
    let names: Vec<String> = target
        .columns
        .iter()
        .enumerate()
        .map(|(index, text)| {
            let number = wordcraft_gnome::i18n::interpolate(
                wordcraft_gnome::t!("Column {number}"),
                &[("number", (index + 1).to_string())],
            );
            let short: String = text.chars().take(30).collect();
            if short.is_empty() {
                number
            } else {
                format!("{number}: {short}")
            }
        })
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let column = adw::ComboRow::new();
    column.set_title(wordcraft_gnome::t!("Sort By"));
    column.set_model(Some(&gtk::StringList::new(&names)));
    column.set_selected(target.column as u32);
    group.add(&column);
    let order = adw::ComboRow::new();
    order.set_title(wordcraft_gnome::t!("Order"));
    order.set_model(Some(&gtk::StringList::new(&[
        wordcraft_gnome::t!("Ascending (A to Z, 1 to 9)"),
        wordcraft_gnome::t!("Descending (Z to A, 9 to 1)"),
    ])));
    group.add(&order);
    let header = adw::SwitchRow::new();
    header.set_title(wordcraft_gnome::t!("Keep the First Row on Top"));
    header.set_active(target.header);
    group.add(&header);
    let apply = gtk::Button::with_label(wordcraft_gnome::t!("Sort"));
    apply.set_widget_name("sort-table-apply");
    apply.add_css_class("suggested-action");
    apply.set_margin_top(18);
    group.add(&apply);
    let valid = panel_target(ui, &dialog);
    let (weak, weak_dialog) = (Rc::downgrade(ui), dialog.downgrade());
    apply.connect_clicked(move |_| {
        let (Some(ui), Some(dialog)) = (weak.upgrade(), weak_dialog.upgrade()) else {
            return;
        };
        if !valid() {
            return;
        }
        dialog.close();
        tools_change(&ui, |s| {
            table_data::sort(
                s,
                column.selected() as usize,
                order.selected() == 1,
                header.is_active(),
            )
        });
        ui.document_box.grab_focus();
    });
    dialog.present(Some(parent));
}
