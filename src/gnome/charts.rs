//! Create a chart, and change what the selected one says: its data, its type and its texts.
use super::*;
use wordcraft_doc::chart::{ChartType, LegendPos};
use wordcraft_gnome::charts::{self, Chart, Origins};

/// Past this many cells the table is not shown, so that opening the dialog takes no time.
const MOST_CELLS: usize = 4000;

fn type_name(kind: ChartType) -> &'static str {
    match kind {
        ChartType::Column => wordcraft_gnome::t!("Columns"),
        ChartType::ColumnStacked => wordcraft_gnome::t!("Stacked Columns"),
        ChartType::Bar => wordcraft_gnome::t!("Bars"),
        ChartType::BarStacked => wordcraft_gnome::t!("Stacked Bars"),
        ChartType::Line => wordcraft_gnome::t!("Lines"),
        ChartType::Area => wordcraft_gnome::t!("Areas"),
        ChartType::Pie => wordcraft_gnome::t!("Pie"),
        ChartType::Doughnut => wordcraft_gnome::t!("Doughnut"),
        ChartType::Scatter => wordcraft_gnome::t!("Scatter"),
    }
}

/// What can be done with the selected chart, for every menu that offers it.
pub(super) const EDIT: [(fn() -> &'static str, &str); 4] = [
    (|| wordcraft_gnome::t!("Edit Chart…"), "chart-edit"),
    (
        || wordcraft_gnome::t!("Size and Position…"),
        "chart-position",
    ),
    (|| wordcraft_gnome::t!("Alternative Text…"), "chart-alt"),
    (|| wordcraft_gnome::t!("Delete Chart"), "chart-delete"),
];

/// Whether an action of [`EDIT`] can be used with the selection.
pub(super) fn usable(s: &Session, action: &str) -> bool {
    match action {
        "chart-edit" => charts::can_edit(s),
        _ => charts::selected(s).is_some(),
    }
}

/// The table of data: the names of the series above, the categories on the left.
struct Sheet {
    grid: gtk::Grid,
    cells: RefCell<Vec<Vec<gtk::Entry>>>,
    /// The places that the rows and columns had in the chart, whose look they keep.
    origins: RefCell<Origins>,
    changed: RefCell<Option<Rc<dyn Fn()>>>,
    filling: Cell<bool>,
}

impl Sheet {
    fn new(table: Vec<Vec<String>>, origins: Origins) -> Rc<Self> {
        let grid = gtk::Grid::new();
        grid.add_css_class("chart-data");
        grid.set_widget_name("chart-data");
        let sheet = Rc::new(Self {
            grid,
            cells: RefCell::default(),
            origins: RefCell::default(),
            changed: RefCell::default(),
            filling: Cell::new(false),
        });
        sheet.fill(table, origins);
        sheet
    }

    fn size(&self) -> (usize, usize) {
        let cells = self.cells.borrow();
        (cells.len(), cells.first().map_or(0, Vec::len))
    }

    fn table(&self) -> Vec<Vec<String>> {
        let cells = self.cells.borrow();
        cells
            .iter()
            .map(|row| row.iter().map(|cell| cell.text().into()).collect())
            .collect()
    }

    fn entry(&self, row: usize, column: usize) -> Option<gtk::Entry> {
        self.cells.borrow().get(row)?.get(column).cloned()
    }

    fn focus(&self, row: usize, column: usize) {
        if let Some(entry) = self.entry(row, column) {
            entry.grab_focus();
        }
    }

    /// Show a table, with room for one more series and one more category.
    fn fill(self: &Rc<Self>, table: Vec<Vec<String>>, origins: Origins) {
        self.filling.set(true);
        while let Some(child) = self.grid.first_child() {
            self.grid.remove(&child);
        }
        self.cells.borrow_mut().clear();
        self.origins.replace(origins);
        let columns = table.iter().map(Vec::len).max().unwrap_or(0).max(1) + 1;
        self.grow(table.len().max(1) + 1, columns);
        for (row, texts) in table.iter().enumerate() {
            for (column, text) in texts.iter().enumerate() {
                if let Some(entry) = self.entry(row, column).filter(|_| !text.is_empty()) {
                    entry.set_text(text);
                }
            }
        }
        self.filling.set(false);
    }

    fn grow(self: &Rc<Self>, rows: usize, columns: usize) {
        let (_, old) = self.size();
        let columns = columns.max(old);
        let count = rows.max(self.size().0);
        for row in 0..count {
            let first = self.cells.borrow().get(row).map_or(0, Vec::len);
            for column in first..columns {
                let entry = self.cell(row, column);
                self.grid.attach(&entry, column as i32, row as i32, 1, 1);
                let mut cells = self.cells.borrow_mut();
                if cells.len() == row {
                    cells.push(Vec::new());
                }
                cells[row].push(entry);
            }
        }
    }

    fn cell(self: &Rc<Self>, row: usize, column: usize) -> gtk::Entry {
        let entry = gtk::Entry::new();
        entry.set_has_frame(false);
        entry.set_width_chars(if column == 0 { 14 } else { 10 });
        entry.set_max_width_chars(14);
        entry.set_hexpand(true);
        if row == 0 || column == 0 {
            entry.add_css_class("chart-head");
        } else {
            gtk::prelude::EntryExt::set_alignment(&entry, 1.);
            entry.set_input_purpose(gtk::InputPurpose::Number);
        }
        if (row, column) == (0, 0) {
            // Nothing goes in the corner.
            entry.set_sensitive(false);
        } else {
            entry.set_widget_name(&format!("chart-cell-{row}-{column}"));
        }
        let values = [("number", row.max(1)), ("column", column.max(1))]
            .map(|(key, n)| (key, n.to_string()));
        accessible_name(
            &entry,
            &wordcraft_gnome::i18n::interpolate(
                match (row, column) {
                    (0, _) => wordcraft_gnome::t!("Name of series {column}"),
                    (_, 0) => wordcraft_gnome::t!("Category {number}"),
                    _ => wordcraft_gnome::t!("Value {number} of series {column}"),
                },
                &values,
            ),
        );
        let weak = Rc::downgrade(self);
        entry.connect_changed(move |entry| {
            if let Some(sheet) = weak.upgrade().filter(|sheet| !sheet.filling.get()) {
                let (rows, columns) = sheet.size();
                if !entry.text().is_empty() {
                    sheet.grow(
                        rows.max(row + 2).min(wordcraft_doc::chart::MAX_POINTS + 1),
                        columns
                            .max(column + 2)
                            .min(wordcraft_doc::chart::MAX_SERIES + 1),
                    );
                }
                sheet.changed();
            }
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(sheet) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            if state.intersects(
                gdk::ModifierType::CONTROL_MASK
                    | gdk::ModifierType::ALT_MASK
                    | gdk::ModifierType::META_MASK,
            ) {
                return glib::Propagation::Proceed;
            }
            let to = match key {
                gdk::Key::Up | gdk::Key::KP_Up => row.checked_sub(1),
                gdk::Key::Down | gdk::Key::KP_Down | gdk::Key::Return | gdk::Key::KP_Enter => {
                    Some(row + 1)
                }
                _ => return glib::Propagation::Proceed,
            };
            if let Some(to) = to {
                sheet.focus(to, column);
            }
            glib::Propagation::Stop
        });
        entry.add_controller(keys);
        // Cells copied from a spreadsheet take as many cells here.
        let weak = Rc::downgrade(self);
        if let Some(text) = entry.delegate().and_downcast::<gtk::Text>() {
            text.connect_paste_clipboard(move |text| {
                let Some(sheet) = weak.upgrade() else { return };
                let clipboard = text.clipboard();
                // The cells decide before the text takes what is there.
                if !clipboard.formats().contains_type(glib::Type::STRING) {
                    return;
                }
                text.stop_signal_emission_by_name("paste-clipboard");
                let (weak, text) = (Rc::downgrade(&sheet), text.downgrade());
                clipboard.read_text_async(gio::Cancellable::NONE, move |read| {
                    let (Some(sheet), Some(text), Ok(Some(read))) =
                        (weak.upgrade(), text.upgrade(), read)
                    else {
                        return;
                    };
                    match charts::cells(&read) {
                        Some(cells) => sheet.paste(row, column, &cells),
                        None => {
                            text.delete_selection();
                            let mut at = text.position();
                            text.insert_text(&read, &mut at);
                            text.set_position(at);
                        }
                    }
                });
            });
        }
        let menu = gio::Menu::new();
        let group = gio::SimpleActionGroup::new();
        for (label, name) in [
            (wordcraft_gnome::t!("Insert Row"), "row-add"),
            (wordcraft_gnome::t!("Insert Column"), "column-add"),
            (wordcraft_gnome::t!("Delete Row"), "row-delete"),
            (wordcraft_gnome::t!("Delete Column"), "column-delete"),
        ] {
            let action = gio::SimpleAction::new(name, None);
            action.set_enabled(match name {
                "row-add" | "row-delete" => row > 0,
                _ => column > 0,
            });
            let weak = Rc::downgrade(self);
            action.connect_activate(move |action, _| {
                if let Some(sheet) = weak.upgrade() {
                    sheet.edit(&action.name(), row, column);
                }
            });
            group.add_action(&action);
            menu.append(Some(label), Some(&format!("chart.{name}")));
        }
        entry.insert_action_group("chart", Some(&group));
        entry.set_extra_menu(Some(&menu));
        entry
    }

    fn paste(self: &Rc<Self>, row: usize, column: usize, cells: &[Vec<String>]) {
        let mut table = self.table();
        let most = (
            wordcraft_doc::chart::MAX_POINTS + 1,
            wordcraft_doc::chart::MAX_SERIES + 1,
        );
        for (i, texts) in cells.iter().enumerate() {
            for (j, text) in texts.iter().enumerate() {
                let (row, column) = (row + i, column + j);
                if row >= most.0 || column >= most.1 || (row, column) == (0, 0) {
                    continue;
                }
                if table.len() <= row {
                    table.resize(row + 1, Vec::new());
                }
                if table[row].len() <= column {
                    table[row].resize(column + 1, String::new());
                }
                table[row][column] = text.clone();
            }
        }
        self.show(table, self.origins.borrow().clone(), (row, column));
    }

    fn edit(self: &Rc<Self>, action: &str, row: usize, column: usize) {
        let mut table = self.table();
        let mut origins = self.origins.borrow().clone();
        let (rows, columns) = self.size();
        origins.rows.resize(rows.max(1) - 1, None);
        origins.series.resize(columns.max(1) - 1, None);
        match action {
            "row-add" => {
                table.insert(row, Vec::new());
                origins.rows.insert(row - 1, None);
            }
            "row-delete" => {
                table.remove(row);
                origins.rows.remove(row - 1);
            }
            "column-add" => {
                for texts in &mut table {
                    texts.insert(column, String::new());
                }
                origins.series.insert(column - 1, None);
            }
            _ => {
                for texts in &mut table {
                    texts.remove(column);
                }
                origins.series.remove(column - 1);
            }
        }
        self.show(table, origins, (row, column));
    }

    /// Show a changed table, without more empty rows and columns at the end than one.
    fn show(
        self: &Rc<Self>,
        mut table: Vec<Vec<String>>,
        origins: Origins,
        (row, column): (usize, usize),
    ) {
        while table.len() > 2 && table.last().is_some_and(|r| r.iter().all(String::is_empty)) {
            table.pop();
        }
        let used = table
            .iter()
            .filter_map(|r| r.iter().rposition(|text| !text.is_empty()))
            .max()
            .map_or(2, |last| (last + 1).max(2));
        for texts in &mut table {
            texts.truncate(used);
        }
        self.fill(table, origins);
        let (rows, columns) = self.size();
        self.focus(row.min(rows - 1), column.min(columns - 1));
        self.changed();
    }

    fn changed(&self) {
        let changed = self.changed.borrow().clone();
        if let Some(changed) = changed {
            changed();
        }
    }

    /// Mark the only cell that is not a number, if there is one.
    fn mark(&self, wrong: Option<(usize, usize)>) {
        for (row, entries) in self.cells.borrow().iter().enumerate() {
            for (column, entry) in entries.iter().enumerate() {
                if wrong == Some((row, column)) {
                    entry.add_css_class("error");
                } else if entry.has_css_class("error") {
                    entry.remove_css_class("error");
                }
            }
        }
    }
}

fn combo(group: &adw::PreferencesGroup, title: &str, name: &str, items: &[&str]) -> adw::ComboRow {
    let row = adw::ComboRow::new();
    row.set_title(title);
    row.set_widget_name(name);
    row.set_model(Some(&gtk::StringList::new(items)));
    group.add(&row);
    row
}

/// Insert a chart, or change the selected one.
pub(super) fn show_chart(ui: &Rc<Ui>, parent: &ApplicationWindow, new: bool) {
    let old = match ui.current.borrow().as_ref() {
        Some(_) if new => Chart::example(),
        Some(doc) => match charts::current(&doc.session) {
            Some(chart) => chart,
            None => return,
        },
        None => return,
    };
    let dialog = adw::Dialog::builder()
        .title(if new {
            wordcraft_gnome::t!("Insert Chart")
        } else {
            wordcraft_gnome::t!("Edit Chart")
        })
        .content_width(640)
        .content_height(760)
        .build();
    dialog.set_widget_name("chart-dialog");
    let header = HeaderBar::new();
    header.set_show_start_title_buttons(false);
    header.set_show_end_title_buttons(false);
    let cancel = gtk::Button::with_label(wordcraft_gnome::t!("Cancel"));
    let weak = dialog.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(dialog) = weak.upgrade() {
            dialog.close();
        }
    });
    header.pack_start(&cancel);
    let apply = gtk::Button::with_label(if new {
        wordcraft_gnome::t!("Insert")
    } else {
        wordcraft_gnome::t!("Apply")
    });
    apply.set_widget_name("chart-apply");
    apply.add_css_class("suggested-action");
    header.pack_end(&apply);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 18);
    content.set_margin_top(6);
    content.set_margin_bottom(18);
    content.set_margin_start(12);
    content.set_margin_end(12);
    let picture = gtk::Picture::new();
    picture.set_widget_name("chart-preview");
    picture.add_css_class("card");
    picture.add_css_class("chart-preview");
    picture.set_content_fit(gtk::ContentFit::Contain);
    picture.set_can_shrink(true);
    picture.set_height_request(190);
    picture.set_overflow(gtk::Overflow::Hidden);
    accessible_name(&picture, wordcraft_gnome::t!("Preview"));
    content.append(&picture);

    let group = adw::PreferencesGroup::new();
    // A type that Leaf does not offer stays while nobody chooses another.
    let own = old.kind.is_none().then_some(None);
    let kinds: Vec<_> = own.into_iter().chain(charts::TYPES.map(Some)).collect();
    let names: Vec<_> = (kinds.iter())
        .map(|k| k.map_or(wordcraft_gnome::t!("As in the Document"), type_name))
        .collect();
    let kind = combo(&group, wordcraft_gnome::t!("Type"), "chart-type", &names);
    kind.set_selected(kinds.iter().position(|k| *k == old.kind).unwrap_or(0) as u32);
    let title = adw::EntryRow::new();
    title.set_title(wordcraft_gnome::t!("Title"));
    title.set_widget_name("chart-title");
    title.set_text(old.title.as_deref().unwrap_or_default());
    let untouched = title.text();
    group.add(&title);
    let places = [
        (None, wordcraft_gnome::t!("None")),
        (Some(LegendPos::Bottom), wordcraft_gnome::t!("Bottom")),
        (Some(LegendPos::Top), wordcraft_gnome::t!("Top")),
        (Some(LegendPos::Left), wordcraft_gnome::t!("Left")),
        (Some(LegendPos::Right), wordcraft_gnome::t!("Right")),
    ];
    let legend = combo(
        &group,
        wordcraft_gnome::t!("Legend"),
        "chart-legend",
        &places.map(|(_, label)| label),
    );
    legend.set_selected(
        places
            .iter()
            .position(|(place, _)| *place == old.legend)
            .unwrap_or(0) as u32,
    );
    let labels = adw::SwitchRow::new();
    labels.set_title(wordcraft_gnome::t!("Show Values"));
    labels.set_widget_name("chart-labels");
    labels.set_active(old.labels);
    group.add(&labels);
    let data = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let heading = gtk::Label::new(Some(wordcraft_gnome::t!("Data")));
    heading.set_xalign(0.);
    heading.add_css_class("heading");
    data.append(&heading);
    let hint = gtk::Label::new(None);
    hint.set_widget_name("chart-hint");
    hint.set_xalign(0.);
    hint.set_wrap(true);
    hint.add_css_class("dim-label");
    data.append(&hint);
    let cells = (old.categories.len() + 1) * (old.series.len() + 1);
    let (editable, linked) = (old.editable_data, old.linked);
    let sheet = (editable && cells <= MOST_CELLS).then(|| {
        Sheet::new(
            old.table(wordcraft_gnome::i18n::decimal_separator()),
            old.origins(),
        )
    });
    if let Some(sheet) = &sheet {
        let scroll = gtk::ScrolledWindow::new();
        scroll.add_css_class("card");
        scroll.set_overflow(gtk::Overflow::Hidden);
        scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        scroll.set_propagate_natural_height(true);
        scroll.set_min_content_height(160);
        scroll.set_max_content_height(300);
        scroll.set_child(Some(&sheet.grid));
        data.append(&scroll);
    }
    content.append(&data);
    content.append(&group);
    let clamp = adw::Clamp::new();
    clamp.set_maximum_size(720);
    clamp.set_child(Some(&content));
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_child(Some(&clamp));
    let toolbar = ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&scroll));
    dialog.set_child(Some(&toolbar));
    dialog.set_focus(Some(&kind));

    // What the dialog says now, or the cell that is not a number.
    let read: Rc<dyn Fn() -> Result<Chart, (usize, usize)>> = {
        let (kind, title, legend) = (kind.clone(), title.clone(), legend.clone());
        let (labels, sheet) = (labels.clone(), sheet.clone());
        Rc::new(move || {
            let mut chart = old.clone();
            chart.kind = kinds[kind.selected() as usize % kinds.len()];
            let text = title.text();
            // An untouched title keeps its spaces and lines.
            if text != untouched {
                chart.title = Some(text.trim().to_owned()).filter(|text| !text.is_empty());
            }
            chart.legend = places[legend.selected() as usize % places.len()].0;
            chart.labels = labels.is_active();
            if let Some(sheet) = &sheet {
                let separator = wordcraft_gnome::i18n::decimal_separator();
                let table = sheet.table();
                let mut same = old.table(separator);
                // What the person did not touch keeps every digit it had.
                for (row, texts) in same.iter_mut().enumerate() {
                    texts.resize(
                        table.get(row).map_or(0, Vec::len).max(texts.len()),
                        String::new(),
                    );
                }
                let width = table.first().map_or(0, Vec::len);
                while same.len() < table.len() {
                    same.push(vec![String::new(); width]);
                }
                if table != same {
                    chart.set_table(&table, &sheet.origins.borrow(), separator)?;
                }
            }
            Ok(chart)
        })
    };
    let refresh: Rc<dyn Fn()> = {
        let (weak, read) = (Rc::downgrade(ui), read.clone());
        let (apply, sheet) = (apply.clone(), sheet.clone());
        let pending: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
        Rc::new(move || {
            let chart = read();
            if let Some(sheet) = &sheet {
                sheet.mark(chart.as_ref().err().copied());
            }
            apply.set_sensitive(chart.as_ref().is_ok_and(|c| !editable || c.has_data()));
            let text = match &chart {
                _ if !editable => wordcraft_gnome::t!(
                    "The data of this chart cannot be changed here. You can change the rest."
                ),
                _ if sheet.is_none() => wordcraft_gnome::t!(
                    "This chart has too much data to edit here. You can change the rest."
                ),
                Err(_) => wordcraft_gnome::t!("The marked cell is not a number."),
                Ok(chart)
                    if chart.kind.is_some_and(ChartType::is_round) && chart.series.len() > 1 =>
                {
                    wordcraft_gnome::t!("This type of chart shows only the first column of values.")
                }
                Ok(chart) if chart.kind == Some(ChartType::Scatter) => {
                    wordcraft_gnome::t!(
                        "The first column has the horizontal position of each point."
                    )
                }
                Ok(_) if linked => wordcraft_gnome::t!(
                    "These data come from another file. If you change them, the chart will no longer follow that file."
                ),
                Ok(_) => wordcraft_gnome::t!(
                    "You can paste cells from a spreadsheet. The last row and column are for new data."
                ),
            };
            hint.set_text(text);
            let Ok(chart) = chart else { return };
            if let Some(waiting) = pending.borrow_mut().take() {
                waiting.remove();
            }
            let (weak, picture, done) = (weak.clone(), picture.clone(), pending.clone());
            let draw = move || {
                let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
                    return;
                };
                let scale = 2. * picture.scale_factor() as f32;
                let current = ui.current.borrow();
                let image = current
                    .as_ref()
                    .and_then(|doc| charts::preview(&doc.session, &chart, new, scale.min(4.)));
                let texture = image.map(|image| {
                    gdk::MemoryTexture::new(
                        image.width as i32,
                        image.height as i32,
                        gdk::MemoryFormat::R8g8b8a8Premultiplied,
                        &glib::Bytes::from_owned(image.rgba),
                        image.width as usize * 4,
                    )
                });
                picture.set_paintable(texture.as_ref());
            };
            pending.replace(Some(glib::timeout_add_local_once(
                std::time::Duration::from_millis(120),
                move || {
                    done.borrow_mut().take();
                    draw();
                },
            )));
        })
    };
    if let Some(sheet) = &sheet {
        sheet.changed.replace(Some(refresh.clone()));
        // The table and its own callbacks end with the dialog.
        let sheet = sheet.clone();
        dialog.connect_closed(move |_| {
            sheet.changed.borrow_mut().take();
        });
    }
    for row in [&kind, &legend] {
        let refresh = refresh.clone();
        row.connect_selected_notify(move |_| refresh());
    }
    let request = refresh.clone();
    labels.connect_active_notify(move |_| request());
    let request = refresh.clone();
    title.connect_changed(move |_| request());
    refresh();

    let valid = panel_target(ui, &dialog);
    let (weak, weak_dialog) = (Rc::downgrade(ui), dialog.downgrade());
    apply.connect_clicked(move |_| {
        let (Some(ui), Some(dialog)) = (weak.upgrade(), weak_dialog.upgrade()) else {
            return;
        };
        let Ok(chart) = read() else { return };
        if !valid() {
            return;
        }
        dialog.close();
        if tools_change(&ui, |s| {
            if new {
                charts::insert(s, &chart)
            } else {
                charts::change(s, &chart).map(|_| ())
            }
        }) {
            caret_ensure_visible(&ui);
        }
        ui.document_box.grab_focus();
    });
    dialog.present(Some(parent));
}

fn edit(ui: &Rc<Ui>, parent: &ApplicationWindow, action: &str) {
    match action {
        "chart-edit" => show_chart(ui, parent, false),
        "chart-position" => super::drawings::show_options(ui, parent),
        "chart-alt" => super::image_options::alt_text(ui),
        _ => {
            tools_change(ui, charts::delete);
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
        let enabled = ui
            .current
            .borrow()
            .as_ref()
            .is_some_and(|doc| usable(&doc.session, action));
        let parent = parent.downgrade();
        context_item(menu, group, pop, ui, label(), action, enabled, move |ui| {
            if let Some(parent) = parent.upgrade() {
                edit(ui, &parent, action);
            }
        });
    }
}

pub(super) fn install(host: &Rc<Workspace>) {
    window_action(host, "insert-chart", |h| {
        if let Some(ui) = selected_ui(h) {
            show_chart(&ui, &h.window, true);
        }
    });
    for (_, action) in EDIT {
        window_action(host, action, move |h| {
            if let Some(ui) = selected_ui(h) {
                let usable = ui
                    .current
                    .borrow()
                    .as_ref()
                    .is_some_and(|doc| usable(&doc.session, action));
                if usable {
                    edit(&ui, &h.window, action);
                }
            }
        });
    }
}
