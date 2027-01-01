//! The buttons of the equation window with structures and signs. Each menu is made the first time
//! it opens.
use super::*;
use wordcraft_gnome::{
    PageImage,
    equation_palette::{Group, Items, groups, sign},
    equations::{self, Notation},
};

/// What a button adds, in both notations.
pub(super) struct Addition {
    pub(super) latex: String,
    pub(super) unicode: String,
}

impl Addition {
    pub(super) fn text(&self, notation: Notation) -> &str {
        match notation {
            Notation::Latex => &self.latex,
            Notation::UnicodeMath => &self.unicode,
        }
    }
}

/// A drawing on white, as ink on nothing: the style sheet turns it light in the dark style.
/// It measures what it does in points, whatever the density of the screen.
pub(super) fn ink(image: PageImage, density: i32) -> Option<gdk::Paintable> {
    let (width, height) = (image.width as i32, image.height as i32);
    let pixels: Vec<u8> = image
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[r, g, b, _]| {
            let paper = (*r).min(*g).min(*b);
            [r - paper, g - paper, b - paper, 255 - paper]
        })
        .collect();
    let texture = gdk::MemoryTexture::new(
        width,
        height,
        gdk::MemoryFormat::R8g8b8a8Premultiplied,
        &glib::Bytes::from_owned(pixels),
        width as usize * 4,
    );
    let size = gtk::graphene::Size::new(
        width as f32 / density as f32,
        height as f32 / density as f32,
    );
    let snapshot = gtk::Snapshot::new();
    snapshot.append_texture(
        &texture,
        &gtk::graphene::Rect::new(0.0, 0.0, size.width(), size.height()),
    );
    snapshot.to_paintable(Some(&size))
}

fn drawing(latex: &str, scale: f32, density: i32) -> gtk::Box {
    let picture = gtk::Picture::new();
    let image = equations::draw(latex, Notation::Latex, true, scale * density as f32);
    picture.set_paintable(image.ok().and_then(|image| ink(image, density)).as_ref());
    picture.set_can_shrink(false);
    picture.set_content_fit(gtk::ContentFit::ScaleDown);
    picture.set_valign(gtk::Align::Center);
    picture.add_css_class("equation-ink");
    // Alone, a picture asks for the height it would have as wide as its cell.
    let cell = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    cell.set_halign(gtk::Align::Center);
    cell.append(&picture);
    cell
}

fn choice(
    content: &gtk::Widget,
    name: &str,
    addition: Addition,
    popover: &gtk::Popover,
    add: &Rc<dyn Fn(&Addition)>,
) -> gtk::FlowBoxChild {
    let button = gtk::Button::new();
    button.set_child(Some(content));
    button.add_css_class("flat");
    button.set_tooltip_text(Some(name));
    accessible_name(&button, name);
    let (popover, add) = (popover.downgrade(), add.clone());
    button.connect_clicked(move |_| {
        if let Some(popover) = popover.upgrade() {
            popover.popdown();
        }
        add(&addition);
    });
    let child = gtk::FlowBoxChild::new();
    // The button takes the keyboard focus, not its cell.
    child.set_focusable(false);
    child.set_child(Some(&button));
    child
}

fn flow(name: &str, columns: u32) -> gtk::FlowBox {
    let flow = gtk::FlowBox::new();
    flow.set_selection_mode(gtk::SelectionMode::None);
    flow.set_homogeneous(true);
    flow.set_min_children_per_line(columns);
    flow.set_max_children_per_line(columns);
    flow.update_property(&[gtk::accessible::Property::Label(name)]);
    flow
}

fn menu(group: &Group, density: i32, add: &Rc<dyn Fn(&Addition)>) -> gtk::Popover {
    let popover = gtk::Popover::new();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    match &group.items {
        Items::Structures(items) => {
            let flow = flow(group.name, if items.len() > 4 { 3 } else { 2 });
            for item in items {
                let addition = Addition {
                    latex: item.latex.into(),
                    unicode: item.unicode.into(),
                };
                let picture = drawing(item.latex, 1.4, density);
                picture.set_size_request(-1, 56);
                flow.append(&choice(
                    picture.upcast_ref(),
                    item.name,
                    addition,
                    &popover,
                    add,
                ));
            }
            content.append(&flow);
        }
        Items::Signs(rows) => {
            for names in *rows {
                let flow = flow(group.name, 9);
                for (name, sign) in names.iter().filter_map(|name| Some((name, sign(name)?))) {
                    let addition = Addition {
                        latex: format!("\\{name} "),
                        unicode: sign.into(),
                    };
                    let label = gtk::Label::new(Some(&sign.to_string()));
                    label.add_css_class("equation-sign");
                    flow.append(&choice(
                        label.upcast_ref(),
                        &format!("\\{name}"),
                        addition,
                        &popover,
                        add,
                    ));
                }
                content.append(&flow);
            }
        }
    }
    popover.set_child(Some(&content));
    popover
}

/// A row with a button for each group. `add` gets what the person chooses.
pub(super) fn palette(density: i32, add: impl Fn(&Addition) + 'static) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.set_homogeneous(true);
    let add: Rc<dyn Fn(&Addition)> = Rc::new(add);
    for (index, group) in groups().into_iter().enumerate() {
        let button = gtk::MenuButton::new();
        button.set_widget_name(&format!("equation-group-{index}"));
        button.add_css_class("flat");
        button.add_css_class("equation-group");
        button.set_child(Some(&drawing(group.face, 1.2, density)));
        button.set_tooltip_text(Some(group.name));
        accessible_name(&button, group.name);
        let add = add.clone();
        button.set_create_popup_func(move |button| {
            if button.popover().is_none() {
                button.set_popover(Some(&menu(&group, density, &add)));
            }
        });
        row.append(&button);
    }
    row
}
