//! The dialog that makes a table style, or changes one of the document's own.
//! The document side lives in `wordcraft_gnome::table_styles`.
use super::*;
use wordcraft_doc::{Rgb, props::TextColor, styles::TablePart};
use wordcraft_gnome::table_styles::{Draft, EDITED, Lines, PARTS, Sample};

const LINES: [Lines; 5] = [
    Lines::Unset,
    Lines::None,
    Lines::All,
    Lines::Outside,
    Lines::Rows,
];

fn part_title(part: TablePart) -> &'static str {
    let name = match part {
        TablePart::FirstRow => PARTS[0],
        TablePart::LastRow => PARTS[1],
        TablePart::Band1Horz => PARTS[2],
        TablePart::FirstCol => PARTS[3],
        TablePart::LastCol => PARTS[4],
        TablePart::Band1Vert => PARTS[5],
        _ => return wordcraft_gnome::t!("Whole Table"),
    };
    table_styles::part_title(name)
}

fn lines_title(lines: Lines) -> &'static str {
    match lines {
        Lines::Unset => wordcraft_gnome::t!("Same as the Table"),
        Lines::None => wordcraft_gnome::t!("No Lines"),
        Lines::All => wordcraft_gnome::t!("All Lines"),
        Lines::Outside => wordcraft_gnome::t!("Outline"),
        Lines::Rows => wordcraft_gnome::t!("Between Rows"),
        Lines::Other => wordcraft_gnome::t!("Mixed"),
    }
}

fn to_rgba(color: Rgb) -> gdk::RGBA {
    let part = |v: u8| f32::from(v) / 255.;
    gdk::RGBA::new(part(color.0), part(color.1), part(color.2), 1.)
}
fn from_rgba(color: &gdk::RGBA) -> Rgb {
    let part = |v: f32| (v * 255.).round() as u8;
    Rgb(part(color.red()), part(color.green()), part(color.blue()))
}

/// A color that a part can have or leave to the rest of the style.
struct ColorRow {
    row: adw::ActionRow,
    color: gtk::ColorDialogButton,
    clear: gtk::Button,
    unset: &'static str,
}

impl ColorRow {
    fn new(group: &adw::PreferencesGroup, title: &str, name: &str, unset: &'static str) -> Self {
        let row = adw::ActionRow::new();
        row.set_title(title);
        let clear = gtk::Button::from_icon_name("edit-clear-symbolic");
        clear.add_css_class("flat");
        clear.set_valign(gtk::Align::Center);
        clear.set_widget_name(&format!("{name}-clear"));
        let remove = wordcraft_gnome::t!("Remove Color");
        clear.set_tooltip_text(Some(remove));
        accessible_name(&clear, remove);
        let color = gtk::ColorDialogButton::new(Some(
            gtk::ColorDialog::builder().with_alpha(false).build(),
        ));
        color.set_valign(gtk::Align::Center);
        color.set_widget_name(name);
        accessible_name(&color, title);
        row.add_suffix(&clear);
        row.add_suffix(&color);
        row.set_activatable_widget(Some(&color));
        group.add(&row);
        Self {
            row,
            color,
            clear,
            unset,
        }
    }
    fn show(&self, color: Option<Rgb>, fallback: Rgb) {
        self.color.set_rgba(&to_rgba(color.unwrap_or(fallback)));
        self.clear.set_visible(color.is_some());
        let unset = if color.is_none() { self.unset } else { "" };
        self.row.set_subtitle(unset);
    }
}

struct Editor {
    draft: RefCell<Draft>,
    syncing: Cell<bool>,
    preview: gtk::DrawingArea,
    sample: Rc<RefCell<Vec<Sample>>>,
    name: adw::EntryRow,
    part: adw::ComboRow,
    fill: ColorRow,
    text: ColorRow,
    bold: adw::SwitchRow,
    italic: adw::SwitchRow,
    lines: adw::ComboRow,
    line_color: ColorRow,
    line_width: adw::SpinRow,
}

impl Editor {
    fn part(&self) -> TablePart {
        EDITED[(self.part.selected() as usize).min(EDITED.len() - 1)]
    }

    /// The places where the chosen part can have lines. The whole table has none to follow.
    fn places(&self) -> Vec<Lines> {
        let whole = self.part() == TablePart::WholeTable;
        let mut out = LINES[usize::from(whole)..].to_vec();
        if self.draft.borrow().lines(self.part()).0 == Lines::Other {
            out.push(Lines::Other);
        }
        out
    }

    fn refresh(&self) {
        self.syncing.set(true);
        let part = self.part();
        let places = self.places();
        let draft = self.draft.borrow();
        let format = draft.part(part);
        self.fill.show(format.fill, Rgb::WHITE);
        let text = match format.chr.color {
            Some(TextColor::Rgb(color)) => Some(color),
            _ => None,
        };
        self.text.show(text, Rgb::BLACK);
        self.bold.set_active(format.chr.bold == Some(true));
        self.italic.set_active(format.chr.italic == Some(true));
        let (kind, line) = draft.lines(part);
        // A table without lines says nothing or says so: it is the same.
        let kind = if part == TablePart::WholeTable && kind == Lines::Unset {
            Lines::None
        } else {
            kind
        };
        let titles: Vec<_> = places.iter().map(|lines| lines_title(*lines)).collect();
        self.lines.set_model(Some(&gtk::StringList::new(&titles)));
        let chosen = places.iter().position(|lines| *lines == kind);
        self.lines.set_selected(chosen.unwrap_or(0) as u32);
        let drawn = !matches!(kind, Lines::Unset | Lines::None);
        self.line_color.row.set_sensitive(drawn);
        self.line_width.set_sensitive(drawn);
        self.line_color.show(line.color, Rgb::BLACK);
        self.line_width.set_value(f64::from(line.width));
        self.sample.replace(draft.sample());
        self.preview.queue_draw();
        self.syncing.set(false);
    }

    fn change(&self, edit: impl FnOnce(&mut Draft, TablePart)) {
        if self.syncing.get() {
            return;
        }
        edit(&mut self.draft.borrow_mut(), self.part());
        self.refresh();
    }

    fn connect(self: &Rc<Self>, save: &gtk::Button) {
        /// Run a method of the editor while it exists.
        fn with(editor: &Rc<Editor>, run: impl Fn(&Editor) + 'static) -> impl Fn() + 'static {
            let weak = Rc::downgrade(editor);
            move || {
                if let Some(editor) = weak.upgrade() {
                    run(&editor);
                }
            }
        }
        let refresh = with(self, |e| {
            if !e.syncing.get() {
                e.refresh();
            }
        });
        self.part.connect_selected_notify(move |_| refresh());
        type Set = fn(&mut Draft, TablePart, Option<Rgb>);
        let line: Set = |draft, part, color| draft.restyle_lines(part, |line| line.color = color);
        let rows: [(&ColorRow, Set); 3] = [
            (&self.fill, Draft::set_fill),
            (&self.text, Draft::set_text),
            (&self.line_color, line),
        ];
        for (row, set) in rows {
            let weak = Rc::downgrade(self);
            row.color.connect_rgba_notify(move |button| {
                if let Some(editor) = weak.upgrade() {
                    let color = from_rgba(&button.rgba());
                    editor.change(|draft, part| set(draft, part, Some(color)));
                }
            });
            let clear = with(self, move |e| {
                e.change(|draft, part| set(draft, part, None))
            });
            row.clear.connect_clicked(move |_| clear());
        }
        let bold = with(self, |e| {
            let on = e.bold.is_active();
            e.change(|draft, part| draft.set_bold(part, on));
        });
        self.bold.connect_active_notify(move |_| bold());
        let italic = with(self, |e| {
            let on = e.italic.is_active();
            e.change(|draft, part| draft.set_italic(part, on));
        });
        self.italic.connect_active_notify(move |_| italic());
        let lines = with(self, |e| {
            if e.syncing.get() {
                return;
            }
            let places = e.places();
            if let Some(lines) = places.get(e.lines.selected() as usize).copied() {
                e.change(|draft, part| {
                    let line = draft.lines(part).1;
                    draft.set_lines(part, lines, line);
                });
            }
        });
        self.lines.connect_selected_notify(move |_| lines());
        let width = with(self, |e| {
            let width = e.line_width.value() as f32;
            e.change(|draft, part| draft.restyle_lines(part, |line| line.width = width));
        });
        self.line_width.connect_value_notify(move |_| width());
        let (weak, save) = (Rc::downgrade(self), save.downgrade());
        let check = move || {
            if let (Some(editor), Some(save)) = (weak.upgrade(), save.upgrade()) {
                let reason = editor.draft.borrow().refused(&editor.name.text());
                save.set_sensitive(reason.is_none());
                save.follow_tooltip(reason);
                if reason.is_some() {
                    editor.name.add_css_class("error");
                } else {
                    editor.name.remove_css_class("error");
                }
            }
        };
        check();
        self.name.connect_changed(move |_| check());
    }
}

pub(super) fn show(ui: &Rc<Ui>) {
    if !tools_change(ui, use_table_target) {
        return;
    }
    let draft = ui
        .current
        .borrow()
        .as_ref()
        .and_then(|d| Draft::new(&d.session));
    let (Some(draft), Some(host)) = (draft, ui.host.upgrade()) else {
        return;
    };
    let existing = draft.existing;
    let dialogs::ActionDialog {
        dialog,
        page,
        apply,
    } = dialogs::action(
        if existing {
            wordcraft_gnome::t!("Change Table Style")
        } else {
            wordcraft_gnome::t!("New Table Style")
        },
        "table-style-dialog",
        wordcraft_gnome::t!("Save"),
    );
    let group = panel_group(&page, "");
    let sample = Rc::new(RefCell::new(Vec::new()));
    let preview = gtk::DrawingArea::new();
    preview.set_content_width(210);
    preview.set_content_height(105);
    preview.set_halign(gtk::Align::Center);
    preview.set_margin_top(6);
    preview.set_margin_bottom(12);
    preview.add_css_class("table-style-paper");
    let cells = sample.clone();
    preview.set_draw_func(move |_, c, w, h| table_styles::draw(c, w, h, &cells.borrow()));
    // It stays in view while the settings scroll.
    if let Some(bars) = dialog.child().and_downcast::<ToolbarView>() {
        bars.add_top_bar(&preview);
    }
    let name = adw::EntryRow::new();
    name.set_title(wordcraft_gnome::t!("Style Name"));
    name.set_widget_name("table-style-name");
    name.set_text(&draft.style.name);
    group.add(&name);

    let group = panel_group(&page, "");
    let part = adw::ComboRow::new();
    part.set_title(wordcraft_gnome::t!("Change the Look Of"));
    part.set_widget_name("table-style-part");
    part.set_model(Some(&gtk::StringList::new(&EDITED.map(part_title))));
    group.add(&part);
    let fill = ColorRow::new(
        &group,
        wordcraft_gnome::t!("Background Color"),
        "table-style-fill",
        wordcraft_gnome::t!("None"),
    );
    let text = ColorRow::new(
        &group,
        wordcraft_gnome::t!("Text Color"),
        "table-style-text",
        wordcraft_gnome::t!("Automatic Color"),
    );
    let switch = |title: &str, name: &str| {
        let row = adw::SwitchRow::new();
        row.set_title(title);
        row.set_widget_name(name);
        group.add(&row);
        row
    };
    let bold = switch(wordcraft_gnome::t!("Bold"), "table-style-bold");
    let italic = switch(wordcraft_gnome::t!("Italic"), "table-style-italic");

    let group = panel_group(&page, "");
    let lines = adw::ComboRow::new();
    lines.set_title(wordcraft_gnome::t!("Lines"));
    lines.set_widget_name("table-style-lines");
    group.add(&lines);
    let line_color = ColorRow::new(
        &group,
        wordcraft_gnome::t!("Line Color"),
        "table-style-line-color",
        wordcraft_gnome::t!("Automatic Color"),
    );
    let line_width = adw::SpinRow::with_range(0.25, 6., 0.25);
    line_width.set_title(wordcraft_gnome::t!("Line Width (Points)"));
    line_width.set_digits(2);
    line_width.set_widget_name("table-style-line-width");
    group.add(&line_width);

    let editor = Rc::new(Editor {
        draft: RefCell::new(draft),
        syncing: Cell::new(false),
        preview,
        sample,
        name,
        part,
        fill,
        text,
        bold,
        italic,
        lines,
        line_color,
        line_width,
    });
    editor.refresh();
    editor.connect(&apply);

    let run = {
        let (weak, valid) = (Rc::downgrade(ui), Rc::new(panel_target(ui, &dialog)));
        let dialog = dialog.downgrade();
        let editor = editor.clone();
        Rc::new(move |delete: bool| {
            let (Some(ui), Some(dialog)) = (weak.upgrade(), dialog.upgrade()) else {
                return;
            };
            let done = valid()
                && tools_change(&ui, |s| {
                    let draft = editor.draft.borrow();
                    if delete {
                        draft.delete(s)
                    } else {
                        draft.save(s, &editor.name.text())
                    }
                });
            if done {
                dialog.close();
                ui.document_box.grab_focus();
            }
        })
    };
    if existing {
        let group = panel_group(&page, "");
        let delete = adw::ActionRow::new();
        delete.set_title(wordcraft_gnome::t!("Delete Style"));
        delete.set_subtitle(wordcraft_gnome::t!(
            "Tables with this style go back to the plain grid."
        ));
        let button = gtk::Button::with_label(wordcraft_gnome::t!("Delete"));
        button.add_css_class("destructive-action");
        button.set_valign(gtk::Align::Center);
        button.set_widget_name("table-style-delete");
        delete.add_suffix(&button);
        group.add(&delete);
        let run = run.clone();
        button.connect_clicked(move |_| run(true));
    }
    apply.connect_clicked(move |_| run(false));
    dialog.present(Some(&host.window));
}
