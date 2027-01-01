//! The style of a table: pictures of the designs, their color and what stands out.
//! The document side lives in `wordcraft_gnome::table_styles`.
use super::*;
use wordcraft_gnome::table_styles::{self as styles, Choice, DESIGNS, PARTS, SAMPLE, Sample};

const PER_ROW: i32 = 3;

struct Picture {
    button: gtk::ToggleButton,
    area: gtk::DrawingArea,
    sample: Rc<RefCell<Vec<Sample>>>,
}

/// What the pictures depend on. Writing in the table leaves them as they are.
type Shown = (
    usize,
    Vec<wordcraft_doc::Rgb>,
    Option<Choice>,
    Option<[bool; 6]>,
    usize,
);

pub(super) struct Gallery {
    ui: std::rc::Weak<Ui>,
    pub(super) page: gtk::Box,
    designs: RefCell<Vec<Picture>>,
    own: gtk::Box,
    own_grid: gtk::Grid,
    color: Cell<usize>,
    colors: RefCell<Vec<(gtk::ToggleButton, gtk::DrawingArea)>>,
    parts: RefCell<Vec<gtk::CheckButton>>,
    shown: RefCell<Option<Shown>>,
}

/// A color as the page shows it, which in dark mode isn't the document's own.
fn rgb(c: &gtk::cairo::Context, color: wordcraft_doc::Rgb) {
    let color = wordcraft_render::RenderOptions {
        dark: adw::StyleManager::default().is_dark(),
        ..Default::default()
    }
    .ink(color);
    let part = |v: u8| f64::from(v) / 255.;
    c.set_source_rgb(part(color.0), part(color.1), part(color.2));
}

/// A table of a few cells on paper, with a dash for the text of each.
pub(super) fn draw(c: &gtk::cairo::Context, width: i32, height: i32, cells: &[Sample]) {
    let (right, bottom) = (f64::from(width) - 4., f64::from(height) - 4.);
    let quarter = std::f64::consts::FRAC_PI_2;
    for (i, (x, y)) in [(4., 4.), (right, 4.), (right, bottom), (4., bottom)]
        .into_iter()
        .enumerate()
    {
        let from = quarter * (i as f64 + 2.);
        c.arc(x, y, 4., from, from + quarter);
    }
    rgb(c, wordcraft_doc::Rgb::WHITE);
    let _ = c.fill();
    let (rows, columns) = SAMPLE;
    let (w, h) = (
        (f64::from(width) - 12.) / columns as f64,
        (f64::from(height) - 12.) / rows as f64,
    );
    let corner = |i: usize| {
        let (x, y) = ((i % columns) as f64 * w, (i / columns) as f64 * h);
        ((x + 6.).round(), (y + 6.).round())
    };
    for (i, cell) in cells.iter().enumerate() {
        let ((x, y), (right, bottom)) = (corner(i), {
            let (x, y) = ((i % columns + 1) as f64 * w, (i / columns + 1) as f64 * h);
            ((x + 6.).round(), (y + 6.).round())
        });
        if let Some(fill) = cell.fill {
            rgb(c, fill);
            c.rectangle(x, y, right - x, bottom - y);
            let _ = c.fill();
        }
        rgb(c, cell.text);
        c.set_line_width(if cell.bold { 2. } else { 1. });
        let middle = ((y + bottom) / 2.).floor() + if cell.bold { 0. } else { 0.5 };
        c.move_to(x + 3., middle);
        c.line_to(right - 3., middle);
        let _ = c.stroke();
    }
    // Lines go over the backgrounds of the cells at both sides.
    for (i, cell) in cells.iter().enumerate() {
        let (x, y) = corner(i);
        let (right, bottom) = (
            (((i % columns + 1) as f64) * w + 6.).round(),
            (((i / columns + 1) as f64) * h + 6.).round(),
        );
        for (line, from, to) in [
            (cell.lines[0], (x, y), (right, y)),
            (cell.lines[1], (x, y), (x, bottom)),
            (cell.lines[2], (x, bottom), (right, bottom)),
            (cell.lines[3], (right, y), (right, bottom)),
        ] {
            let Some(line) = line else { continue };
            rgb(c, line.color.unwrap_or(wordcraft_doc::Rgb::BLACK));
            let double = line.style == wordcraft_doc::props::BorderStyle::Double;
            c.set_line_width(if line.width >= 1. { 2. } else { 1. });
            for offset in if double { [-0.5, 1.5] } else { [0.5, 0.5] } {
                let (dx, dy) = if from.1 == to.1 {
                    (0., offset)
                } else {
                    (offset, 0.)
                };
                c.move_to(from.0 + dx, from.1 + dy);
                c.line_to(to.0 + dx, to.1 + dy);
            }
            let _ = c.stroke();
        }
    }
}

impl Picture {
    fn new(name: &str, title: &str) -> Self {
        let sample = Rc::new(RefCell::new(Vec::new()));
        let area = gtk::DrawingArea::new();
        area.set_content_width(84);
        area.set_content_height(48);
        area.add_css_class("table-style-paper");
        let cells = sample.clone();
        area.set_draw_func(move |_, c, w, h| draw(c, w, h, &cells.borrow()));
        let button = gtk::ToggleButton::new();
        button.add_css_class("flat");
        button.add_css_class("table-style");
        button.set_widget_name(name);
        button.set_tooltip_text(Some(title));
        button.set_child(Some(&area));
        accessible_name(&button, title);
        Self {
            button,
            area,
            sample,
        }
    }
    fn show(&self, sample: Vec<Sample>, current: bool) {
        self.button.set_active(current);
        self.sample.replace(sample);
        self.area.queue_draw();
    }
}

fn heading(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("caption-heading");
    label.add_css_class("dim-label");
    label.set_xalign(0.);
    label.set_margin_start(8);
    label.set_margin_top(2);
    label
}

fn grid() -> gtk::Grid {
    let grid = gtk::Grid::new();
    grid.set_halign(gtk::Align::Center);
    grid.set_row_spacing(2);
    grid.set_column_spacing(2);
    grid
}

pub(super) fn part_title(part: &str) -> &'static str {
    match part {
        "headerRow" => wordcraft_gnome::t!("Header Row"),
        "totalRow" => wordcraft_gnome::t!("Total Row"),
        "bandedRows" => wordcraft_gnome::t!("Alternate Rows"),
        "firstColumn" => wordcraft_gnome::t!("First Column"),
        "lastColumn" => wordcraft_gnome::t!("Last Column"),
        _ => wordcraft_gnome::t!("Alternate Columns"),
    }
}

/// The page of the gallery, empty until it is shown for the first time: a document without
/// table styles pays nothing for them.
pub(super) fn page(ui: &Rc<Ui>) -> gtk::Box {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 6);
    page.set_widget_name("table-styles");
    let weak = Rc::downgrade(ui);
    page.connect_map(move |page| {
        let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        let built = ui.table_gallery.borrow().clone();
        let gallery = built.unwrap_or_else(|| {
            let gallery = Gallery::install(&ui, page);
            ui.table_gallery.replace(Some(gallery.clone()));
            gallery
        });
        gallery.refresh();
    });
    page
}

impl Gallery {
    fn install(ui: &Rc<Ui>, page: &gtk::Box) -> Rc<Self> {
        let gallery = Rc::new(Self {
            ui: Rc::downgrade(ui),
            page: page.clone(),
            designs: RefCell::default(),
            own: gtk::Box::new(gtk::Orientation::Vertical, 6),
            own_grid: grid(),
            color: Cell::new(1),
            colors: RefCell::default(),
            parts: RefCell::default(),
            shown: RefCell::default(),
        });
        // The document's own styles go first: they are what its author uses.
        gallery
            .own
            .append(&heading(wordcraft_gnome::t!("In This Document")));
        gallery.own.append(&gallery.own_grid);
        // A document with one style of its own shows it where the first design would be.
        let pictures = gtk::Box::new(gtk::Orientation::Vertical, 2);
        pictures.set_halign(gtk::Align::Center);
        gallery.own_grid.set_halign(gtk::Align::Start);
        pictures.append(&gallery.own);
        let designs = grid();
        for (i, design) in DESIGNS.iter().enumerate() {
            let picture = Picture::new(&format!("table-style-{i}"), design.title());
            designs.attach(
                &picture.button,
                i as i32 % PER_ROW,
                i as i32 / PER_ROW,
                1,
                1,
            );
            let weak = Rc::downgrade(&gallery);
            picture.button.connect_clicked(move |_| {
                if let Some(gallery) = weak.upgrade() {
                    let color = gallery.color.get();
                    let color = if DESIGNS[i].colored { color } else { 0 };
                    gallery.apply(&Choice::Design(i, color));
                }
            });
            gallery.designs.borrow_mut().push(picture);
        }
        pictures.append(&designs);
        gallery.page.append(&pictures);

        let colors = grid();
        colors.set_widget_name("table-style-colors");
        for n in 0..styles::COLORS {
            let title = if n == 0 {
                wordcraft_gnome::t!("Gray").to_string()
            } else {
                wordcraft_gnome::i18n::interpolate(
                    wordcraft_gnome::t!("Theme Color {number}"),
                    &[("number", n.to_string())],
                )
            };
            let area = gtk::DrawingArea::new();
            area.set_content_width(20);
            area.set_content_height(20);
            let button = gtk::ToggleButton::new();
            for class in ["flat", "circular", "table-style-color"] {
                button.add_css_class(class);
            }
            button.set_widget_name(&format!("table-style-color-{n}"));
            button.set_tooltip_text(Some(&title));
            button.set_child(Some(&area));
            accessible_name(&button, &title);
            let weak = Rc::downgrade(&gallery);
            button.connect_clicked(move |_| {
                if let Some(gallery) = weak.upgrade() {
                    gallery.choose_color(n);
                }
            });
            colors.attach(&button, n as i32, 0, 1, 1);
            gallery.colors.borrow_mut().push((button, area));
        }
        gallery.page.append(&colors);

        gallery
            .page
            .append(&heading(wordcraft_gnome::t!("Emphasized Rows and Columns")));
        let parts = gtk::Grid::new();
        parts.set_column_homogeneous(true);
        parts.set_column_spacing(6);
        parts.set_margin_start(8);
        parts.set_margin_end(8);
        parts.set_margin_bottom(4);
        for (i, part) in PARTS.into_iter().enumerate() {
            let check = gtk::CheckButton::with_label(part_title(part));
            check.set_widget_name(&format!("table-style-part-{part}"));
            parts.attach(&check, i as i32 / 3, i as i32 % 3, 1, 1);
            let weak = Rc::downgrade(&gallery);
            check.connect_toggled(move |check| {
                let Some(gallery) = weak.upgrade() else {
                    return;
                };
                let Some(ui) = gallery.ui.upgrade().filter(|ui| !ui.closed.get()) else {
                    return;
                };
                let now = ui
                    .current
                    .borrow()
                    .as_ref()
                    .and_then(|d| styles::parts(&d.session));
                if now.is_some_and(|now| now[i] != check.is_active()) {
                    let on = check.is_active();
                    tools_change(&ui, |s| {
                        use_table_target(s)?;
                        styles::set_part(s, part, on)
                    });
                    gallery.refresh();
                }
            });
            gallery.parts.borrow_mut().push(check);
        }
        gallery.page.append(&parts);
        let customize = gtk::Button::with_label(wordcraft_gnome::t!("Customize Style…"));
        customize.add_css_class("flat");
        customize.set_widget_name("table-style-customize");
        if let Some(label) = customize.child().and_downcast::<gtk::Label>() {
            label.set_xalign(0.);
        }
        let weak = Rc::downgrade(&gallery);
        customize.connect_clicked(move |button| {
            let Some(ui) = weak.upgrade().and_then(|g| g.ui.upgrade()) else {
                return;
            };
            if let Some(popover) = button
                .ancestor(gtk::Popover::static_type())
                .and_downcast::<gtk::Popover>()
            {
                close_format_popover(&popover);
            }
            table_style_dialog::show(&ui);
        });
        gallery.page.append(&customize);
        gallery
    }

    fn apply(self: &Rc<Self>, choice: &Choice) {
        if let Some(ui) = self.ui.upgrade().filter(|ui| !ui.closed.get()) {
            tools_change(&ui, |s| {
                use_table_target(s)?;
                if styles::current(s).as_ref() == Some(choice) && !styles::covered(s) {
                    return Ok(());
                }
                styles::apply(s, choice)
            });
        }
        // The button that was pressed changed by itself.
        self.shown.take();
        self.refresh();
    }

    /// A color shows the designs in it, and changes that of a table that has one of them.
    fn choose_color(self: &Rc<Self>, n: usize) {
        self.color.set(n);
        let current = self.ui.upgrade().and_then(|ui| {
            let current = ui.current.borrow();
            styles::current(&current.as_ref()?.session)
        });
        match current {
            Some(Choice::Design(i, color)) if DESIGNS[i].colored && color != n => {
                self.apply(&Choice::Design(i, n));
            }
            _ => {
                self.shown.take();
                self.refresh();
            }
        }
    }

    /// Show the table at the caret, without changing the document.
    pub(super) fn refresh(self: &Rc<Self>) {
        let Some(ui) = self.ui.upgrade().filter(|_| self.page.is_mapped()) else {
            return;
        };
        let state = ui.current.borrow();
        let Some(s) = state.as_ref().map(|d| &d.session) else {
            return;
        };
        let current = styles::current(s);
        let previous = self.shown.borrow().as_ref().and_then(|s| s.2.clone());
        if let Some(Choice::Design(i, color)) = current
            && DESIGNS[i].colored
            && previous != current
        {
            self.color.set(color);
        }
        let color = self.color.get();
        let parts = styles::parts(s);
        let shown: Shown = (
            std::sync::Arc::as_ptr(&s.doc.styles) as usize,
            s.doc.settings.theme_colors.clone(),
            current.clone(),
            parts,
            color,
        );
        if self.shown.borrow().as_ref() == Some(&shown) {
            return;
        }
        let pictures: Vec<_> = (0..DESIGNS.len())
            .map(|i| {
                let choice = Choice::Design(i, if DESIGNS[i].colored { color } else { 0 });
                (
                    styles::sample(s, &choice),
                    current.as_ref() == Some(&choice),
                )
            })
            .collect();
        let own: Vec<_> = styles::of_document(&s.doc)
            .into_iter()
            .map(|(id, name)| {
                let choice = Choice::Style(id);
                let current = current.as_ref() == Some(&choice);
                (styles::sample(s, &choice), name, choice, current)
            })
            .collect();
        let tones: Vec<_> = (0..styles::COLORS)
            .map(|n| match styles::color(&s.doc, n) {
                // The gray designs come from the color of the text.
                color if n == 0 => color.with_lum(|l| l * 0.5 + 0.5),
                color => color,
            })
            .collect();
        drop(state);
        self.shown.replace(Some(shown));
        for (picture, (sample, current)) in self.designs.borrow().iter().zip(pictures) {
            picture.show(sample, current);
        }
        for (n, (button, area)) in self.colors.borrow().iter().enumerate() {
            button.set_active(n == color);
            let tone = tones[n];
            area.set_draw_func(move |_, c, w, h| {
                rgb(c, tone);
                let (x, y) = (f64::from(w) / 2., f64::from(h) / 2.);
                c.arc(x, y, x.min(y), 0., std::f64::consts::TAU);
                let _ = c.fill();
            });
        }
        if let Some(parts) = parts {
            for (check, on) in self.parts.borrow().iter().zip(parts) {
                check.set_active(on);
            }
        }
        self.show_own(own);
    }

    fn show_own(self: &Rc<Self>, own: Vec<(Vec<Sample>, String, Choice, bool)>) {
        let focused = self.own_grid.focus_child().map(|w| w.widget_name());
        while let Some(child) = self.own_grid.first_child() {
            self.own_grid.remove(&child);
        }
        self.own.set_visible(!own.is_empty());
        for (i, (sample, title, choice, current)) in own.into_iter().enumerate() {
            let picture = Picture::new(&format!("table-style-own-{i}"), &title);
            picture.show(sample, current);
            let (column, row) = (i as i32 % PER_ROW, i as i32 / PER_ROW);
            self.own_grid.attach(&picture.button, column, row, 1, 1);
            let weak = Rc::downgrade(self);
            picture.button.connect_clicked(move |_| {
                if let Some(gallery) = weak.upgrade() {
                    // The pictures are made again, this one too: let its click end first.
                    let choice = choice.clone();
                    glib::idle_add_local_once(move || gallery.apply(&choice));
                }
            });
            if focused.as_ref() == Some(&picture.button.widget_name()) {
                picture.button.grab_focus();
            }
        }
    }
}
