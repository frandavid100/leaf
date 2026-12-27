//! Border controls of the table properties: target, placement, line and preview.
//! The document side lives in `wordcraft_gnome::cell_borders`.
use super::*;
use serde_json::{Value, json};
use wordcraft_gnome::cell_borders;

const STYLES: [&str; 8] = [
    "single", "double", "dotted", "dashed", "thick", "triple", "dotDash", "wave",
];
const KINDS: [&str; 10] = [
    "all", "outside", "inside", "none", "top", "bottom", "left", "right", "insideH", "insideV",
];
/// Lines of the drawings: edge, then both ends in a unit square.
const LINES: [(&str, [f64; 4]); 6] = [
    ("top", [0., 0., 1., 0.]),
    ("bottom", [0., 1., 1., 1.]),
    ("left", [0., 0., 0., 1.]),
    ("right", [1., 0., 1., 1.]),
    ("insideH", [0., 0.5, 1., 0.5]),
    ("insideV", [0.5, 0., 0.5, 1.]),
];

fn edges_of(kind: &str) -> &'static [&'static str] {
    match kind {
        "top" => &["top"],
        "bottom" => &["bottom"],
        "left" => &["left"],
        "right" => &["right"],
        "outside" => &["top", "bottom", "left", "right"],
        "inside" => &["insideH", "insideV"],
        "insideH" => &["insideH"],
        "insideV" => &["insideV"],
        "all" => &["top", "bottom", "left", "right", "insideH", "insideV"],
        _ => &[],
    }
}

/// Whether the target already looks like this placement.
pub(super) fn shows(state: &Value, kind: &str) -> bool {
    if kind == "none" {
        return state.is_object() && state["any"] != true;
    }
    let mut edges = edges_of(kind)
        .iter()
        .filter_map(|edge| state["edges"].get(*edge))
        .peekable();
    edges.peek().is_some() && edges.all(|shown| *shown == true)
}

/// What to draw of one edge: nothing when the target has none, a faint guide without a
/// line, a solid line, or a dashed one when it differs.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Edge {
    Absent,
    Off,
    On,
    Mixed,
}
impl Edge {
    pub(super) fn of(value: Option<&Value>) -> Self {
        match value.map(Value::as_bool) {
            None => Self::Absent,
            Some(None) => Self::Mixed,
            Some(Some(true)) => Self::On,
            Some(Some(false)) => Self::Off,
        }
    }
}

/// A placement's icon: its lines over the outline of the target's other ones.
pub(super) fn icon(kind: &'static str, columns: bool) -> gtk::DrawingArea {
    let icon = gtk::DrawingArea::new();
    icon.set_content_width(20);
    icon.set_content_height(20);
    icon.set_halign(gtk::Align::Center);
    icon.set_valign(gtk::Align::Center);
    icon.set_draw_func(move |w, c, _, _| {
        draw(w, c, (2., 2., 16.), |edge| {
            if edge == "insideV" && !columns {
                Edge::Absent
            } else if edges_of(kind).contains(&edge) {
                Edge::On
            } else {
                Edge::Off
            }
        });
    });
    icon
}

pub(super) fn draw(
    widget: &gtk::DrawingArea,
    c: &gtk::cairo::Context,
    (x, y, size): (f64, f64, f64),
    edge: impl Fn(&str) -> Edge,
) {
    let fg = widget.color();
    let (r, g, b) = (fg.red() as f64, fg.green() as f64, fg.blue() as f64);
    for pass in [false, true] {
        for (name, [x1, y1, x2, y2]) in LINES {
            let shown = edge(name);
            if shown == Edge::Absent || pass == (shown == Edge::Off) {
                continue;
            }
            c.set_source_rgba(r, g, b, if pass { 1. } else { 0.25 });
            c.set_line_width(if pass { 2. } else { 1. });
            c.set_dash(if shown == Edge::Mixed { &[3., 3.] } else { &[] }, 0.);
            c.move_to(x + x1 * size, y + y1 * size);
            c.line_to(x + x2 * size, y + y2 * size);
            let _ = c.stroke();
        }
    }
}

/// A color swatch filling a square area of twice `center`.
pub(super) fn dot(c: &gtk::cairo::Context, center: f64, color: &gdk::RGBA) {
    let (r, g, b) = (color.red(), color.green(), color.blue());
    c.set_source_rgba(r as f64, g as f64, b as f64, 1.);
    c.arc(center, center, center - 2., 0., std::f64::consts::TAU);
    let _ = c.fill();
}

pub(super) struct BorderControls {
    /// The line the next placement uses. It follows a uniform target, so the
    /// controls always show what a placement will draw.
    line: RefCell<Value>,
    state: RefCell<Value>,
    whole: Cell<bool>,
    scope: adw::ComboRow,
    preview: gtk::DrawingArea,
    placements: Vec<(&'static str, gtk::Button)>,
    style: adw::ComboRow,
    width: gtk::SpinButton,
    color: adw::ExpanderRow,
    swatch: gtk::DrawingArea,
    picker: Rc<InlineColor>,
}

impl BorderControls {
    /// Show the target's borders without editing the document.
    pub(super) fn refresh(&self, ui: &Rc<Ui>) {
        let state = ui
            .current
            .borrow()
            .as_ref()
            .and_then(|d| cell_borders::state(&d.session, self.whole.get()))
            .unwrap_or_default();
        let old = ui.format_syncing.replace(true);
        let any = state["any"] == true;
        for key in ["style", "width", "color"] {
            if any && !state[key].is_null() {
                self.line.borrow_mut()[key] = state[key].clone();
            }
        }
        let line = self.line.borrow().clone();
        let shown = |key: &str| {
            if any {
                state[key].clone()
            } else {
                line[key].clone()
            }
        };
        self.style.set_selected(
            shown("style")
                .as_str()
                .and_then(|v| STYLES.iter().position(|s| *s == v))
                .map_or(gtk::INVALID_LIST_POSITION, |i| i as u32),
        );
        if !control_has_focus(&self.width) {
            let width = shown("width").as_f64();
            if let Some(width) = width {
                self.width.set_value(width);
            } else {
                self.width.set_text("");
            }
            self.width
                .set_tooltip_text(width.is_none().then_some(wordcraft_gnome::t!("Mixed")));
        }
        let color = shown("color");
        self.color.set_subtitle(&match color.as_str() {
            None => wordcraft_gnome::t!("Mixed").to_string(),
            Some("auto") => wordcraft_gnome::t!("Automatic").to_string(),
            Some(hex) => format!("#{hex}"),
        });
        self.swatch
            .set_visible(color.as_str().is_some_and(|c| c != "auto"));
        self.swatch.queue_draw();
        self.picker
            .sync_state(color.as_str().filter(|c| *c != "auto"), color.is_null());
        for (kind, button) in &self.placements {
            if kind.starts_with("inside") {
                button.set_sensitive(
                    edges_of(kind)
                        .iter()
                        .any(|edge| state["edges"].get(*edge).is_some()),
                );
            }
            let on = shows(&state, kind);
            button.update_state(&[gtk::accessible::State::Pressed(if on {
                gtk::AccessibleTristate::True
            } else {
                gtk::AccessibleTristate::False
            })]);
            if on {
                button.add_css_class("current-style");
            } else {
                button.remove_css_class("current-style");
            }
        }
        self.state.replace(state);
        self.preview.queue_draw();
        ui.format_syncing.set(old);
    }

    fn change(
        self: &Rc<Self>,
        ui: &Rc<Ui>,
        placement: Option<&str>,
        property: Option<(&str, Value)>,
    ) -> bool {
        if let Some((key, value)) = &property {
            self.line.borrow_mut()[*key] = value.clone();
        }
        let mut line = self.line.borrow().clone();
        if line["color"] == "auto" {
            line["color"] = Value::Null;
        }
        let whole = self.whole.get();
        let ok = tools_change(ui, |s| {
            cell_borders::change(s, whole, placement, property, &line)
        });
        self.refresh(ui);
        ok
    }
}

/// Whether an edit goes to the selected cells or to the whole table, and where it starts:
/// a plain caret edits the table, as this window always did; a block of cells, itself.
pub(super) fn scope_row(ui: &Rc<Ui>, name: &str) -> (adw::ComboRow, bool) {
    let scope = adw::ComboRow::new();
    scope.set_widget_name(name);
    scope.set_title(wordcraft_gnome::t!("Apply To"));
    scope.set_model(Some(&gtk::StringList::new(&[
        wordcraft_gnome::t!("Selected Cells"),
        wordcraft_gnome::t!("Whole Table"),
    ])));
    let whole = ui
        .current
        .borrow()
        .as_ref()
        .is_none_or(|d| d.session.cell_range().is_none());
    scope.set_selected(u32::from(whole));
    (scope, whole)
}

/// The name of a placement on cells.
pub(super) fn title(kind: &str) -> &'static str {
    match kind {
        "all" => wordcraft_gnome::t!("All"),
        "outside" => wordcraft_gnome::t!("Outside"),
        "inside" => wordcraft_gnome::t!("Inside"),
        "none" => wordcraft_gnome::t!("No Borders"),
        "top" => wordcraft_gnome::t!("Top"),
        "bottom" => wordcraft_gnome::t!("Bottom"),
        "left" => wordcraft_gnome::t!("Left"),
        "right" => wordcraft_gnome::t!("Right"),
        "insideH" => wordcraft_gnome::t!("Between Rows"),
        _ => wordcraft_gnome::t!("Between Columns"),
    }
}

pub(super) fn build(
    page: &adw::PreferencesPage,
    ui: &Rc<Ui>,
    w: &adw::PreferencesDialog,
) -> Rc<BorderControls> {
    let g = panel_group(page, wordcraft_gnome::t!("Borders"));
    let (scope, whole) = scope_row(ui, "table-border-scope");
    g.add(&scope);

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 18);
    row.set_halign(gtk::Align::Center);
    row.set_margin_top(12);
    row.set_margin_bottom(12);
    let preview = gtk::DrawingArea::new();
    preview.set_widget_name("table-border-preview");
    preview.set_accessible_role(gtk::AccessibleRole::Presentation);
    preview.set_content_width(96);
    preview.set_content_height(96);
    preview.set_valign(gtk::Align::Center);
    row.append(&preview);
    let grid = gtk::Grid::new();
    grid.add_css_class("table-borders");
    grid.set_row_spacing(6);
    grid.set_column_spacing(6);
    grid.set_valign(gtk::Align::Center);
    row.append(&grid);
    let mut placements = Vec::new();
    for (i, kind) in KINDS.into_iter().enumerate() {
        let title = title(kind);
        let b = gtk::Button::new();
        b.set_widget_name(&format!("table-border-{kind}"));
        b.set_size_request(40, 40);
        b.set_tooltip_text(Some(title));
        accessible_name(&b, title);
        b.set_child(Some(&icon(kind, true)));
        grid.attach(&b, i as i32 % 4, i as i32 / 4, 1, 1);
        placements.push((kind, b));
    }
    let holder = adw::PreferencesRow::new();
    holder.set_activatable(false);
    holder.set_focusable(false);
    holder.set_child(Some(&row));
    g.add(&holder);

    let style = adw::ComboRow::new();
    style.set_widget_name("table-border-style");
    style.set_title(wordcraft_gnome::t!("Line Style"));
    style.set_model(Some(&gtk::StringList::new(&[
        wordcraft_gnome::t!("Single"),
        wordcraft_gnome::t!("Double"),
        wordcraft_gnome::t!("Dotted"),
        wordcraft_gnome::t!("Dashed"),
        wordcraft_gnome::t!("Thick"),
        wordcraft_gnome::t!("Triple"),
        wordcraft_gnome::t!("Dot Dash"),
        wordcraft_gnome::t!("Wavy"),
    ])));
    g.add(&style);
    let width = panel_number(&g, wordcraft_gnome::t!("Thickness (pt)"), 0.5, 0.25, 6.);
    width.set_widget_name("table-border-width");
    width.set_digits(2);
    width.set_increments(0.25, 1.);
    let color = adw::ExpanderRow::new();
    color.set_widget_name("table-border-color");
    color.set_title(wordcraft_gnome::t!("Color"));
    let swatch = gtk::DrawingArea::new();
    swatch.set_content_width(24);
    swatch.set_content_height(24);
    swatch.set_valign(gtk::Align::Center);
    color.add_suffix(&swatch);
    g.add(&color);

    let controls = Rc::new_cyclic(|weak: &std::rc::Weak<BorderControls>| {
        let (target, ui, valid) = (weak.clone(), Rc::downgrade(ui), panel_target(ui, w));
        let picker = embedded_color_chooser("table-border-chooser", None, move |hex| {
            let (Some(controls), Some(ui)) = (target.upgrade(), ui.upgrade()) else {
                return false;
            };
            let hex = hex.trim_start_matches('#');
            valid() && controls.change(&ui, None, Some(("color", json!(hex))))
        });
        BorderControls {
            line: RefCell::new(json!({"style":"single","width":0.5,"color":"auto"})),
            state: RefCell::default(),
            whole: Cell::new(whole),
            scope,
            preview,
            placements,
            style,
            width,
            color,
            swatch,
            picker,
        }
    });
    let picker_row = adw::PreferencesRow::new();
    picker_row.set_activatable(false);
    picker_row.set_focusable(false);
    controls.picker.widget.set_margin_top(12);
    controls.picker.widget.set_margin_bottom(12);
    controls.picker.widget.set_margin_start(12);
    controls.picker.widget.set_margin_end(12);
    picker_row.set_child(Some(&controls.picker.widget));
    controls.color.add_row(&picker_row);

    let weak = Rc::downgrade(&controls);
    controls.preview.set_draw_func(move |w, c, _, _| {
        if let Some(controls) = weak.upgrade() {
            let state = controls.state.borrow();
            draw(w, c, (8., 8., 80.), |edge| {
                Edge::of(state["edges"].get(edge))
            });
        }
    });
    let weak = Rc::downgrade(&controls);
    controls.swatch.set_draw_func(move |_, c, _, _| {
        let color = weak.upgrade().and_then(|controls| {
            gdk::RGBA::parse(format!("#{}", controls.line.borrow()["color"].as_str()?)).ok()
        });
        if let Some(color) = color {
            dot(c, 12., &color);
        }
    });
    let (weak, weak_ui) = (Rc::downgrade(&controls), Rc::downgrade(ui));
    controls.scope.connect_selected_notify(move |scope| {
        if let (Some(controls), Some(ui)) = (weak.upgrade(), weak_ui.upgrade()) {
            controls.whole.set(scope.selected() == 1);
            controls.refresh(&ui);
        }
    });
    for (kind, button) in &controls.placements {
        let (weak, weak_ui) = (Rc::downgrade(&controls), Rc::downgrade(ui));
        let (kind, valid) = (*kind, panel_target(ui, w));
        button.connect_clicked(move |_| {
            if let (Some(controls), Some(ui)) = (weak.upgrade(), weak_ui.upgrade()) {
                if valid() {
                    controls.change(&ui, Some(kind), None);
                }
            }
        });
    }
    let (weak, weak_ui) = (Rc::downgrade(&controls), Rc::downgrade(ui));
    let valid = panel_target(ui, w);
    controls.style.connect_selected_notify(move |row| {
        if let (Some(controls), Some(ui)) = (weak.upgrade(), weak_ui.upgrade()) {
            if let Some(style) = STYLES.get(row.selected() as usize) {
                if !ui.format_syncing.get() && valid() {
                    controls.change(&ui, None, Some(("style", json!(style))));
                }
            }
        }
    });
    let (weak, weak_ui) = (Rc::downgrade(&controls), Rc::downgrade(ui));
    let valid = panel_target(ui, w);
    bind_numeric(ui, &controls.width, move |value| {
        let (Some(controls), Some(ui)) = (weak.upgrade(), weak_ui.upgrade()) else {
            return Err("Document closed".into());
        };
        if !valid() {
            return Err(
                wordcraft_gnome::t!("The document has changed; open this dialog again.").into(),
            );
        }
        if controls.change(&ui, None, Some(("width", json!(value)))) {
            Ok(())
        } else {
            Err("Cannot change borders".into())
        }
    });
    controls.refresh(ui);
    controls
}
