//! Cell margin controls of the table properties: the selected cells' or the table's.
//! The document side lives in `wordcraft_gnome::cell_margins`.
use super::*;
use wordcraft_gnome::cell_margins;

const POINTS_PER_CM: f64 = 72. / 2.54;

pub(super) struct MarginControls {
    whole: Cell<bool>,
    scope: adw::ComboRow,
    sides: Vec<(&'static str, gtk::SpinButton)>,
    inherit: adw::ActionRow,
    button: gtk::Button,
}

impl MarginControls {
    /// Show the target's margins without editing the document.
    pub(super) fn refresh(&self, ui: &Rc<Ui>) {
        let whole = self.whole.get();
        let Some(state) = ui
            .current
            .borrow()
            .as_ref()
            .and_then(|d| cell_margins::state(&d.session, whole))
        else {
            return;
        };
        let old = ui.format_syncing.replace(true);
        for (side, n) in &self.sides {
            if control_has_focus(n) {
                continue;
            }
            let value = state[*side].as_f64();
            if let Some(value) = value {
                n.set_value(value / POINTS_PER_CM);
            } else {
                n.set_text("");
            }
            n.set_tooltip_text(value.is_none().then_some(wordcraft_gnome::t!("Mixed")));
        }
        let own = state["own"].as_u64() > Some(0);
        self.button.set_sensitive(own);
        self.inherit.set_subtitle(match (own, whole) {
            (false, _) => wordcraft_gnome::t!("All these cells follow the table."),
            (true, false) => wordcraft_gnome::t!("The selection has its own margins."),
            (true, true) => {
                wordcraft_gnome::t!("Some cells have their own margins and keep them.")
            }
        });
        ui.format_syncing.set(old);
    }
}

pub(super) fn build(
    page: &adw::PreferencesPage,
    ui: &Rc<Ui>,
    w: &adw::PreferencesDialog,
) -> Rc<MarginControls> {
    let g = panel_group(page, wordcraft_gnome::t!("Cell Margins (cm)"));
    g.set_widget_name("table-cell-margins");
    let (scope, whole) = table_borders::scope_row(ui, "table-margin-scope");
    g.add(&scope);
    let mut sides = Vec::new();
    for (label, side) in [
        (wordcraft_gnome::t!("Top"), "top"),
        (wordcraft_gnome::t!("Bottom"), "bottom"),
        (wordcraft_gnome::t!("Left"), "left"),
        (wordcraft_gnome::t!("Right"), "right"),
    ] {
        let n = panel_number(&g, label, 0., 0., cell_margins::MAX / POINTS_PER_CM);
        n.set_widget_name(&format!("table-margin-{side}"));
        n.set_digits(3);
        n.set_width_chars(6);
        n.set_increments(0.1, 0.5);
        sides.push((side, n));
    }
    let inherit = adw::ActionRow::new();
    inherit.set_title(wordcraft_gnome::t!("Use the Table's Margins"));
    let button = gtk::Button::with_label(wordcraft_gnome::t!("Restore"));
    button.set_widget_name("table-margin-inherit");
    button.set_valign(gtk::Align::Center);
    accessible_name(&button, wordcraft_gnome::t!("Use the Table's Margins"));
    inherit.add_suffix(&button);
    g.add(&inherit);

    let controls = Rc::new(MarginControls {
        whole: Cell::new(whole),
        scope,
        sides,
        inherit,
        button,
    });
    let (weak, weak_ui) = (Rc::downgrade(&controls), Rc::downgrade(ui));
    controls.scope.connect_selected_notify(move |scope| {
        if let (Some(controls), Some(ui)) = (weak.upgrade(), weak_ui.upgrade()) {
            controls.whole.set(scope.selected() == 1);
            controls.refresh(&ui);
        }
    });
    for (side, n) in &controls.sides {
        let (weak, weak_ui) = (Rc::downgrade(&controls), Rc::downgrade(ui));
        let (side, valid) = (*side, panel_target(ui, w));
        bind_numeric(ui, n, move |value| {
            let (Some(controls), Some(ui)) = (weak.upgrade(), weak_ui.upgrade()) else {
                return Err("Document closed".into());
            };
            if !valid() {
                return Err(wordcraft_gnome::t!(
                    "The document has changed; open this dialog again."
                )
                .into());
            }
            let whole = controls.whole.get();
            let done = tools_change(&ui, |s| {
                cell_margins::set(s, whole, side, value * POINTS_PER_CM)
            });
            controls.refresh(&ui);
            if done {
                Ok(())
            } else {
                Err("Cannot change margins".into())
            }
        });
    }
    let (weak, weak_ui) = (Rc::downgrade(&controls), Rc::downgrade(ui));
    let valid = panel_target(ui, w);
    controls.button.connect_clicked(move |_| {
        if let (Some(controls), Some(ui)) = (weak.upgrade(), weak_ui.upgrade()) {
            if valid() {
                let whole = controls.whole.get();
                tools_change(&ui, |s| cell_margins::inherit(s, whole));
                controls.refresh(&ui);
            }
        }
    });
    controls.refresh(ui);
    controls
}
