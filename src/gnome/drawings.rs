//! Insert shapes and text boxes, and change how the selected one looks.
use super::*;
use wordcraft_doc::para::Wrap;
use wordcraft_gnome::{
    drawings::{self, Look},
    shape_kinds,
};

fn shape_name(id: &str) -> &'static str {
    match id {
        "arrow" => wordcraft_gnome::t!("Arrow"),
        "line" => wordcraft_gnome::t!("Line"),
        "rectangle" => wordcraft_gnome::t!("Rectangle"),
        "rounded" => wordcraft_gnome::t!("Rounded Rectangle"),
        "ellipse" => wordcraft_gnome::t!("Ellipse"),
        "double-arrow" => wordcraft_gnome::t!("Double Arrow"),
        "triangle" => wordcraft_gnome::t!("Triangle"),
        "right-triangle" => wordcraft_gnome::t!("Right Triangle"),
        "diamond" => wordcraft_gnome::t!("Diamond"),
        "parallelogram" => wordcraft_gnome::t!("Parallelogram"),
        "pentagon" => wordcraft_gnome::t!("Pentagon"),
        "hexagon" => wordcraft_gnome::t!("Hexagon"),
        "star" => wordcraft_gnome::t!("Star"),
        "cross" => wordcraft_gnome::t!("Cross"),
        "heart" => wordcraft_gnome::t!("Heart"),
        "cylinder" => wordcraft_gnome::t!("Cylinder"),
        "double-block" => wordcraft_gnome::t!("Double Block Arrow"),
        "speech" => wordcraft_gnome::t!("Speech Bubble"),
        "thought" => wordcraft_gnome::t!("Thought Bubble"),
        _ => wordcraft_gnome::t!("Block Arrow"),
    }
}

/// What can be done with the selected shape, for every menu that offers it.
pub(super) const EDIT: [(fn() -> &'static str, &str); 4] = [
    (|| wordcraft_gnome::t!("Shape Options…"), "shape-options"),
    (|| wordcraft_gnome::t!("Flip Horizontally"), "shape-flip-h"),
    (|| wordcraft_gnome::t!("Flip Vertically"), "shape-flip-v"),
    (|| wordcraft_gnome::t!("Delete Shape"), "shape-delete"),
];

pub(super) fn shapes_menu() -> gio::Menu {
    let shapes = gio::Menu::new();
    menu_item(
        &shapes,
        wordcraft_gnome::t!("Text Box"),
        "insert-text-box",
        None,
    );
    for id in drawings::SHAPES {
        menu_item(&shapes, shape_name(id), &format!("insert-shape-{id}"), None);
    }
    menu_item(
        &shapes,
        wordcraft_gnome::t!("More Shapes"),
        "elements-more-shapes",
        None,
    );
    shapes
}

pub(super) fn more_shapes_menu() -> gio::Menu {
    let shapes = gio::Menu::new();
    for id in drawings::MORE_SHAPES {
        menu_item(&shapes, shape_name(id), &format!("insert-shape-{id}"), None);
    }
    shapes
}

/// A switch that turns a color on, and the color itself.
#[derive(Clone)]
struct ColorRows {
    on: adw::SwitchRow,
    color: gtk::ColorDialogButton,
}

impl ColorRows {
    fn new(
        group: &adw::PreferencesGroup,
        title: &str,
        name: &str,
        color: Option<&str>,
        other: &str,
    ) -> Self {
        let on = adw::SwitchRow::new();
        on.set_title(title);
        on.set_widget_name(name);
        on.set_active(color.is_some());
        group.add(&on);
        let button = gtk::ColorDialogButton::new(Some(
            gtk::ColorDialog::builder().with_alpha(false).build(),
        ));
        if let Ok(rgba) = gdk::RGBA::parse(format!("#{}", color.unwrap_or(other))) {
            button.set_rgba(&rgba);
        }
        button.set_valign(gtk::Align::Center);
        accessible_name(&button, wordcraft_gnome::t!("Color"));
        let row = adw::ActionRow::new();
        row.set_title(wordcraft_gnome::t!("Color"));
        row.add_suffix(&button);
        row.set_activatable_widget(Some(&button));
        on.bind_property("active", &row, "sensitive")
            .sync_create()
            .build();
        group.add(&row);
        Self { on, color: button }
    }

    fn connect(&self, change: &Rc<dyn Fn()>) {
        let request = change.clone();
        self.on.connect_active_notify(move |_| request());
        let request = change.clone();
        self.color.connect_rgba_notify(move |_| request());
    }

    fn value(&self) -> Option<String> {
        self.on.is_active().then(|| {
            rgba_hex(&self.color.rgba())
                .trim_start_matches('#')
                .to_uppercase()
        })
    }
}

fn number(
    group: &adw::PreferencesGroup,
    title: &str,
    name: &str,
    (least, most, step): (f64, f64, f64),
    value: f32,
) -> adw::SpinRow {
    let row = adw::SpinRow::with_range(least, most, step);
    row.set_title(title);
    row.set_widget_name(name);
    row.set_digits(1);
    row.set_value(f64::from(value));
    group.add(&row);
    row
}

/// Changes what the selected shape is; a shape that Leaf does not draw shows none chosen.
fn kind_row(ui: &Rc<Ui>, group: &adw::PreferencesGroup) {
    let current = ui.current.borrow().as_ref().and_then(|doc| {
        let (_, object) = drawings::shape(&doc.session)?;
        shape_kinds::of(object)
    });
    let names: Vec<_> = shape_kinds::names().collect();
    let labels: Vec<_> = names.iter().map(|name| shape_name(name)).collect();
    let row = adw::ComboRow::new();
    row.set_title(wordcraft_gnome::t!("Shape"));
    row.set_widget_name("shape-kind");
    row.set_model(Some(&gtk::StringList::new(&labels)));
    row.set_selected(
        names
            .iter()
            .position(|name| Some(*name) == current)
            .map_or(gtk::INVALID_LIST_POSITION, |i| i as u32),
    );
    group.add(&row);
    let ui = Rc::downgrade(ui);
    row.connect_selected_notify(move |row| {
        if let (Some(ui), Some(name)) = (ui.upgrade(), names.get(row.selected() as usize)) {
            tools_change(&ui, |s| shape_kinds::change(s, name));
        }
    });
}

pub(super) fn show_options(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    let (old, fills) = match ui.current.borrow().as_ref() {
        Some(doc) => match drawings::look(&doc.session) {
            Some(look) => (look, drawings::can_fill(&doc.session)),
            None => return,
        },
        None => return,
    };
    let dialog = preferences_dialog(wordcraft_gnome::t!("Shape Options"));
    dialog.set_search_enabled(false);
    dialog.set_widget_name("shape-options");
    let page = panel_page(&dialog, wordcraft_gnome::t!("Shape Options"));
    let fill = fills.then(|| {
        kind_row(ui, &panel_group(&page, ""));
        ColorRows::new(
            &panel_group(&page, ""),
            wordcraft_gnome::t!("Fill"),
            "shape-fill",
            old.fill.as_deref(),
            "FFFFFF",
        )
    });
    let group = panel_group(&page, "");
    let stroke = ColorRows::new(
        &group,
        wordcraft_gnome::t!("Outline"),
        "shape-outline",
        old.stroke.as_deref(),
        "000000",
    );
    let thickness = number(
        &group,
        wordcraft_gnome::t!("Thickness (pt)"),
        "shape-thickness",
        (0.5, 72., 0.5),
        old.stroke_width,
    );
    let group = panel_group(&page, wordcraft_gnome::t!("Size and Position"));
    let width = number(
        &group,
        &units::label(wordcraft_gnome::t!("Width")),
        "shape-width",
        (1. / units::points(), 2000. / units::points(), 0.1),
        old.width / units::points() as f32,
    );
    width.set_digits(2);
    let least = if old.height < 1. { 0. } else { 1. };
    let height = number(
        &group,
        &units::label(wordcraft_gnome::t!("Height")),
        "shape-height",
        (least / units::points(), 2000. / units::points(), 0.1),
        old.height / units::points() as f32,
    );
    height.set_digits(2);
    let rotation = number(
        &group,
        wordcraft_gnome::t!("Rotation (degrees)"),
        "shape-rotation",
        (0., 359.9, 1.),
        old.rotation,
    );
    let wraps = [
        (Wrap::Inline, wordcraft_gnome::t!("In Line with the Text")),
        (Wrap::Square, wordcraft_gnome::t!("Text Around It")),
        (
            Wrap::TopAndBottom,
            wordcraft_gnome::t!("Text Above and Below"),
        ),
        (Wrap::BehindText, wordcraft_gnome::t!("Behind the Text")),
        (
            Wrap::InFrontOfText,
            wordcraft_gnome::t!("In Front of the Text"),
        ),
    ];
    let wrap = adw::ComboRow::new();
    wrap.set_title(wordcraft_gnome::t!("Text Wrapping"));
    wrap.set_widget_name("shape-wrap");
    wrap.set_model(Some(&gtk::StringList::new(&wraps.map(|(_, label)| label))));
    // The tight ways of wrapping, which Leaf does not offer, look like the square one.
    let chosen = wraps.iter().position(|(w, _)| *w == old.wrap).unwrap_or(1) as u32;
    wrap.set_selected(chosen);
    group.add(&wrap);

    let change = {
        let (fill, stroke) = (fill.clone(), stroke.clone());
        let (thickness, rotation) = (thickness.clone(), rotation.clone());
        let (width, height, wrap) = (width.clone(), height.clone(), wrap.clone());
        dialogs::live(ui, &dialog, move |ui| {
            // The rows round what they show, so only what was really moved changes.
            let value = |row: &adw::SpinRow, old: f32, unit: f64| {
                let new = (row.value() * unit) as f32;
                let shown = 0.6 * unit as f32 * 10f32.powi(-(row.digits() as i32));
                if (new - old).abs() < shown { old } else { new }
            };
            let new = Look {
                fill: match &fill {
                    Some(fill) => fill.value(),
                    None => old.fill.clone(),
                },
                stroke: stroke.value(),
                stroke_width: value(&thickness, old.stroke_width, 1.),
                width: value(&width, old.width, units::points()),
                height: value(&height, old.height, units::points()),
                rotation: value(&rotation, old.rotation, 1.),
                wrap: if wrap.selected() == chosen {
                    old.wrap
                } else {
                    wraps[wrap.selected() as usize].0
                },
            };
            tools_change(ui, |s| drawings::set_look(s, &new).map(|_| ()));
        })
    };
    if let Some(fill) = &fill {
        fill.connect(&change);
    }
    stroke.connect(&change);
    for row in [&thickness, &width, &height, &rotation] {
        let request = change.clone();
        row.connect_value_notify(move |_| request());
    }
    wrap.connect_selected_notify(move |_| change());
    dialog.present(Some(parent));
}

fn edit(ui: &Rc<Ui>, parent: &ApplicationWindow, action: &str) {
    match action {
        "shape-options" => show_options(ui, parent),
        "shape-delete" => {
            tools_change(ui, drawings::delete);
        }
        _ => {
            tools_change(ui, |s| drawings::flip(s, action == "shape-flip-v"));
        }
    }
}

pub(super) fn context_items(
    menu: &gio::Menu,
    group: &gio::SimpleActionGroup,
    pop: &gtk::PopoverMenu,
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
) {
    for (label, action) in EDIT {
        let parent = parent.downgrade();
        context_item(menu, group, pop, ui, label(), action, true, move |ui| {
            if let Some(parent) = parent.upgrade() {
                edit(ui, &parent, action);
            }
        });
    }
}

pub(super) fn install(host: &Rc<Workspace>) {
    for (_, action) in EDIT {
        window_action(host, action, move |h| {
            if let Some(ui) = selected_ui(h) {
                edit(&ui, &h.window, action);
            }
        });
    }
    window_action(host, "insert-text-box", |h| {
        if let Some(ui) = selected_ui(h) {
            tools_change(&ui, drawings::insert_text_box);
            ui.document_box.grab_focus();
        }
    });
    for id in drawings::SHAPES.into_iter().chain(drawings::MORE_SHAPES) {
        window_action(host, &format!("insert-shape-{id}"), move |h| {
            if let Some(ui) = selected_ui(h) {
                tools_change(&ui, |s| drawings::insert_shape(s, id));
                ui.document_box.grab_focus();
            }
        });
    }
}
