//! Fill in the fields of a form from the page, and explain what a restricted document allows.
use super::*;
use wordcraft_gnome::forms::{self, Field, Kind};
use wordcraft_gnome::t;

type Fields = Rc<[Field]>;
/// A field's place on a page, in points of that page.
type Place = (usize, (f32, f32, f32, f32));

#[derive(Default)]
pub(super) struct Forms {
    fields: RefCell<Option<((u64, u64), Fields)>>,
    places: RefCell<Option<((u64, u64), Rc<[Place]>)>>,
    banner: RefCell<Option<adw::Banner>>,
    explained: Cell<Option<(u64, u64)>>,
    refusal: Rc<RefCell<Option<Toast>>>,
}

fn all(ui: &Ui, d: &Current) -> Fields {
    let key = (d.session.document_id(), d.session.rev());
    if let Some((_, fields)) = ui.forms.fields.borrow().as_ref().filter(|(k, _)| *k == key) {
        return fields.clone();
    }
    let fields: Fields = forms::fields(&d.session.doc).into();
    ui.forms.fields.replace(Some((key, fields.clone())));
    fields
}

fn places(d: &mut Current, field: &Field, page: usize) -> Vec<Place> {
    d.session
        .layout()
        .selection_rects(&d.session.doc, &field.from, &field.to, page)
        .into_iter()
        .filter(|(_, r)| r.w > 0.)
        .map(|(page, r)| (page, (r.x, r.y, r.w, r.h)))
        .collect()
}

/// The field under a point of the canvas. The nearest position isn't enough: it may be just
/// outside a field's markers, or the point far from any text.
fn under(ui: &Rc<Ui>, x: f64, y: f64) -> Option<Field> {
    let (page, px, py) = page_point(ui, x, y, None)?;
    let (_, pos) = inspect_canvas_point(ui, x, y)?;
    let mut current = ui.current.try_borrow_mut().ok()?;
    let d = current.as_mut()?;
    let fields = all(ui, d);
    fields
        .iter()
        .filter(|f| f.activates() && f.from.story == pos.story)
        .filter(|f| f.from.path <= pos.path && pos.path <= f.to.path)
        .find(|f| {
            places(d, f, page).iter().any(|(p, (x, y, w, h))| {
                *p == page && (*x..=x + w).contains(&px) && (*y..=y + h).contains(&py)
            })
        })
        .cloned()
}

pub(super) fn hover(ui: &Rc<Ui>, x: f64, y: f64) -> Option<&'static str> {
    under(ui, x, y).map(|_| "pointer")
}

/// A plain click on the page.
pub(super) fn press(ui: &Rc<Ui>, x: f64, y: f64) -> bool {
    let Some(field) = under(ui, x, y) else {
        return false;
    };
    activate(ui, &field);
    true
}

/// The field the caret is in or, for one without text of its own, the one selected.
fn here(ui: &Rc<Ui>) -> Option<Field> {
    let current = ui.current.borrow();
    let d = current.as_ref()?;
    let fields = all(ui, d);
    let (from, to) = d.session.sel.ordered();
    let exact = fields.iter().find(|f| f.from == from && f.to == to);
    exact
        .or_else(|| forms::touching(&fields, &from).find(|f| f.on_page() && to <= f.to))
        .filter(|f| f.activates())
        .cloned()
}

/// Space and Enter press or open a field that can't be typed in. Input methods own Space, so it
/// arrives as text.
pub(super) fn press_here(ui: &Rc<Ui>) -> bool {
    let field = here(ui).filter(|f| !f.takes_typing());
    field.as_ref().map(|f| activate(ui, f)).is_some()
}

/// Alt+Down opens any field and Tab goes through those of a protected form.
pub(super) fn key(ui: &Rc<Ui>, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
    let held = modifiers & gtk::accelerator_get_default_mod_mask();
    let back = key == gdk::Key::ISO_Left_Tab || held == gdk::ModifierType::SHIFT_MASK;
    match key {
        gdk::Key::Tab | gdk::Key::ISO_Left_Tab
            if held.is_empty() || held == gdk::ModifierType::SHIFT_MASK =>
        {
            advance(ui, back)
        }
        gdk::Key::Return | gdk::Key::KP_Enter if held.is_empty() => press_here(ui),
        gdk::Key::Down | gdk::Key::KP_Down if held == gdk::ModifierType::ALT_MASK => {
            here(ui).as_ref().map(|f| activate(ui, f)).is_some()
        }
        _ => false,
    }
}

fn advance(ui: &Rc<Ui>, back: bool) -> bool {
    let next = {
        let mut current = ui.current.borrow_mut();
        let Some(d) = current.as_mut().filter(|d| forms::tab_moves(&d.session)) else {
            return false;
        };
        let fields = all(ui, d);
        let from = d.session.sel.ordered().0;
        let Some(next) = forms::next(&fields, &from, back).cloned() else {
            return false;
        };
        let _ = forms::select(&mut d.session, &next);
        next
    };
    refresh_selection(ui);
    caret_ensure_visible(ui);
    if matches!(next.kind, Kind::Entry { .. }) {
        activate(ui, &next);
    }
    true
}

fn change(
    ui: &Rc<Ui>,
    field: &Field,
    f: impl FnOnce(&mut Session, &Field) -> Result<(), String>,
) -> bool {
    tools_change(ui, |s| {
        f(s, field)?;
        // Its length may have changed, but not where it starts.
        let fields = forms::fields(&s.doc);
        match fields.iter().find(|f| f.from == field.from) {
            Some(field) => forms::select(s, field),
            None => Ok(()),
        }
    })
}

fn activate(ui: &Rc<Ui>, field: &Field) {
    match &field.kind {
        Kind::CheckBox { .. } => {
            change(ui, field, forms::toggle);
        }
        Kind::List { items, chosen } => show_list(ui, field, items, *chosen),
        Kind::Date { value } => show_date(ui, field, *value),
        Kind::Entry { value, max } => show_entry(ui, field, value, *max),
        Kind::Text => {}
    }
}

/// What closing a field's popover does.
type Outcome = Rc<RefCell<Option<Box<dyn FnOnce(&Rc<Ui>)>>>>;

fn popover(ui: &Rc<Ui>, field: &Field, name: &str, content: &impl IsA<gtk::Widget>) -> Outcome {
    let pop = gtk::Popover::new();
    pop.set_widget_name(name);
    pop.set_child(Some(content));
    let title = if field.name.is_empty() {
        t!("Form Field")
    } else {
        field.name.as_str()
    };
    pop.update_property(&[gtk::accessible::Property::Label(title)]);
    pop.set_position(gtk::PositionType::Bottom);
    pop.set_parent(&ui.document_box);
    if let Some(rect) = on_canvas(ui, field) {
        pop.set_pointing_to(Some(&rect));
    }
    let outcome = Outcome::default();
    let (weak, result) = (Rc::downgrade(ui), outcome.clone());
    pop.connect_closed(move |pop| {
        let (weak, result, pop) = (weak.clone(), result.clone(), pop.clone());
        // The popover is still handling the event that closed it.
        glib::idle_add_local_once(move || {
            if pop.parent().is_some() {
                pop.unparent();
            }
            let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
                return;
            };
            ui.document_box.grab_focus();
            let action = result.borrow_mut().take();
            if let Some(action) = action {
                action(&ui);
            }
        });
    });
    pop.popup();
    outcome
}

fn close(widget: &impl IsA<gtk::Widget>) {
    if let Some(pop) = widget
        .ancestor(gtk::Popover::static_type())
        .and_downcast::<gtk::Popover>()
    {
        pop.popdown();
    }
}

pub(super) fn on_canvas(ui: &Rc<Ui>, field: &Field) -> Option<gdk::Rectangle> {
    let mut current = ui.current.borrow_mut();
    let d = current.as_mut()?;
    let hint = d.session.page_hint;
    let (page, (x, y, w, h)) = *places(d, field, hint).last()?;
    let frame = d.page_frames.get(page)?.compute_bounds(&ui.document_box)?;
    let zoom = d.page_zoom(page);
    Some(gdk::Rectangle::new(
        (frame.x() + x * zoom) as i32,
        (frame.y() + y * zoom) as i32,
        (w * zoom).max(1.) as i32,
        (h * zoom).max(1.) as i32,
    ))
}

fn show_list(ui: &Rc<Ui>, field: &Field, items: &[String], chosen: Option<usize>) {
    let list = gtk::ListBox::new();
    list.set_widget_name("form-list-items");
    list.set_selection_mode(gtk::SelectionMode::Browse);
    list.add_css_class("navigation-sidebar");
    accessible_name(&list, t!("Choose an Option"));
    for item in items {
        let label = gtk::Label::new(Some(item));
        label.set_xalign(0.);
        label.set_wrap(true);
        label.set_max_width_chars(48);
        list.append(&label);
    }
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_propagate_natural_height(true);
    scroll.set_max_content_height(320);
    scroll.set_child(Some(&list));
    let outcome = popover(ui, field, "form-list", &scroll);
    let row = chosen.and_then(|i| list.row_at_index(i32::try_from(i).ok()?));
    list.select_row(row.as_ref());
    match row.or_else(|| list.row_at_index(0)) {
        Some(row) => row.grab_focus(),
        None => list.grab_focus(),
    };
    let field = field.clone();
    list.connect_row_activated(move |list, row| {
        let (field, index) = (field.clone(), usize::try_from(row.index()).unwrap_or(0));
        outcome.replace(Some(Box::new(move |ui| {
            change(ui, &field, |s, f| forms::choose(s, f, index));
        })));
        close(list);
    });
}

fn show_date(ui: &Rc<Ui>, field: &Field, value: Option<(i32, u32, u32)>) {
    let calendar = gtk::Calendar::new();
    calendar.set_widget_name("form-calendar");
    if let Some(date) = value.and_then(|(y, m, d)| {
        glib::DateTime::from_local(y, i32::try_from(m).ok()?, i32::try_from(d).ok()?, 12, 0, 0.)
            .ok()
    }) {
        calendar.select_day(&date);
    }
    let today = gtk::Button::with_label(t!("Today"));
    let choose = gtk::Button::with_label(t!("Choose"));
    choose.set_widget_name("form-date-choose");
    choose.add_css_class("suggested-action");
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_homogeneous(true);
    for button in [&today, &choose] {
        button.set_hexpand(true);
        buttons.append(button);
    }
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.append(&calendar);
    content.append(&buttons);
    let outcome = popover(ui, field, "form-date", &content);
    calendar.grab_focus();
    let set = {
        let (field, content) = (field.clone(), content.downgrade());
        Rc::new(move |date: glib::DateTime| {
            let field = field.clone();
            let day = (
                date.year(),
                date.month().unsigned_abs(),
                date.day_of_month().unsigned_abs(),
            );
            outcome.replace(Some(Box::new(move |ui| {
                change(ui, &field, |s, f| forms::set_date(s, f, day));
            })));
            if let Some(content) = content.upgrade() {
                close(&content);
            }
        })
    };
    let now = set.clone();
    today.connect_clicked(move |_| {
        if let Ok(date) = glib::DateTime::now_local() {
            now(date);
        }
    });
    // Enter takes the day chosen with the arrow keys and Space.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (weak, enter) = (calendar.downgrade(), set.clone());
    keys.connect_key_pressed(move |_, key, _, _| match weak.upgrade() {
        Some(calendar) if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) => {
            enter(calendar.date());
            glib::Propagation::Stop
        }
        _ => glib::Propagation::Proceed,
    });
    calendar.add_controller(keys);
    let weak = calendar.downgrade();
    choose.connect_clicked(move |_| {
        if let Some(calendar) = weak.upgrade() {
            set(calendar.date());
        }
    });
}

/// Leaving the entry keeps what was typed; only Escape leaves the field as it was.
fn show_entry(ui: &Rc<Ui>, field: &Field, value: &str, max: Option<usize>) {
    let entry = gtk::Entry::new();
    entry.set_widget_name("form-entry-text");
    entry.set_text(value);
    entry.set_width_chars(28);
    entry.set_max_length(max.and_then(|n| i32::try_from(n).ok()).unwrap_or(0));
    accessible_name(&entry, t!("Text of the Field"));
    let outcome = popover(ui, field, "form-entry", &entry);
    entry.grab_focus();
    let keep = {
        let (field, value, outcome) = (field.clone(), value.to_owned(), outcome.clone());
        Rc::new(move |text: String, then: Option<bool>| {
            let (field, changed) = (field.clone(), text != value);
            outcome.replace(Some(Box::new(move |ui| {
                if changed {
                    change(ui, &field, |s, f| forms::write(s, f, &text));
                }
                if let Some(back) = then {
                    advance(ui, back);
                }
            })));
        })
    };
    let typed = keep.clone();
    entry.connect_changed(move |entry| typed(entry.text().into(), None));
    let done = keep.clone();
    entry.connect_activate(move |entry| {
        done(entry.text().into(), Some(false));
        close(entry);
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = entry.downgrade();
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        let Some(entry) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        match key {
            gdk::Key::Escape => {
                outcome.borrow_mut().take();
            }
            gdk::Key::Tab | gdk::Key::ISO_Left_Tab => {
                let back = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
                keep(entry.text().into(), Some(back));
            }
            _ => return glib::Propagation::Proceed,
        }
        close(&entry);
        glib::Propagation::Stop
    });
    entry.add_controller(keys);
}

/// Shade what can be filled in while the rest of the page can't be changed.
pub(super) fn paint(ui: &Rc<Ui>, cr: &gtk::cairo::Context, page: usize, zoom: f64) {
    let Ok(mut current) = ui.current.try_borrow_mut() else {
        return;
    };
    let Some(d) = current.as_mut() else { return };
    if d.session.doc.settings.protection.as_deref() != Some("forms") {
        return;
    }
    let key = (d.session.document_id(), d.session.rev());
    let known = ui.forms.places.borrow().clone();
    let shown = match known.filter(|(k, _)| *k == key) {
        Some((_, shown)) => shown,
        None => {
            let shown: Rc<[Place]> = all(ui, d).iter().flat_map(|f| places(d, f, 0)).collect();
            ui.forms.places.replace(Some((key, shown.clone())));
            shown
        }
    };
    cr.set_source_rgba(0.21, 0.52, 0.89, 0.14);
    for (_, (x, y, w, h)) in shown.iter().filter(|(p, _)| *p == page) {
        cr.rectangle(
            f64::from(*x) * zoom,
            f64::from(*y) * zoom,
            f64::from(*w) * zoom,
            f64::from(*h) * zoom,
        );
    }
    let _ = cr.fill();
}

pub(super) fn banner() -> adw::Banner {
    let banner = adw::Banner::new("");
    banner.set_widget_name("restriction-banner");
    banner
}

pub(super) fn install(ui: &Rc<Ui>, banner: &adw::Banner) {
    let weak = Rc::downgrade(ui);
    banner.connect_button_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            allow_editing(&ui);
        }
    });
    ui.forms.banner.replace(Some(banner.clone()));
}

/// Show what the open document allows, or nothing when it can be changed freely.
pub(super) fn sync(ui: &Rc<Ui>) {
    let Some(banner) = ui.forms.banner.borrow().clone() else {
        return;
    };
    let now = document_identity(ui);
    if now.is_some() && ui.forms.explained.replace(now) == now {
        return;
    }
    let state = ui.current.borrow().as_ref().and_then(|d| {
        forms::restriction(&d.session).map(|r| (r, forms::needs_password(&d.session.doc)))
    });
    if let Some((restriction, password)) = state {
        banner.set_title(restriction.text());
        banner.set_button_label(Some(if password {
            t!("Allow Editing…")
        } else {
            t!("Allow Editing")
        }));
    }
    banner.set_revealed(state.is_some());
}

fn allow_editing(ui: &Rc<Ui>) {
    let password = ui
        .current
        .borrow()
        .as_ref()
        .is_some_and(|d| forms::needs_password(&d.session.doc));
    if password {
        ask_password(
            ui,
            t!("The author of this document protected it with a password."),
        );
    } else {
        lift(ui, "");
    }
}

fn lift(ui: &Rc<Ui>, password: &str) {
    let result = match ui.current.borrow_mut().as_mut() {
        Some(d) => forms::allow_editing(&mut d.session, password),
        None => return,
    };
    match result {
        Ok(()) => {
            after_content_change(ui);
            ui.document_box.grab_focus();
            ui.toasts
                .add_toast(Toast::new(t!("The whole document can be changed now")));
        }
        Err(error) => ask_password(ui, &error),
    }
}

fn ask_password(ui: &Rc<Ui>, body: &str) {
    let Some(host) = ui.host.upgrade() else {
        return;
    };
    let dialog = adw::AlertDialog::new(Some(t!("Allow Editing?")), Some(body));
    dialog.set_widget_name("allow-editing");
    let password = passwords::entry(t!("Password"), "allow-editing-password");
    dialog.set_extra_child(Some(&password));
    dialog.add_response("cancel", t!("Cancel"));
    dialog.add_response("allow", t!("Allow Editing"));
    dialog.set_response_appearance("allow", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("allow"));
    dialog.set_close_response("cancel");
    dialog.set_focus(Some(&password));
    let weak = Rc::downgrade(ui);
    dialog.connect_response(Some("allow"), move |_, _| {
        if let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) {
            lift(&ui, &password.text());
        }
    });
    dialog.present(Some(&host.window));
}

/// Say why a change failed: once, however many keys were pressed, when the document is locked.
pub(super) fn show_error(ui: &Rc<Ui>, error: &str) {
    let refusal = ui
        .current
        .borrow()
        .as_ref()
        .and_then(|d| forms::refusal(&d.session.doc));
    let Some(text) = refusal else {
        ui.toasts.add_toast(Toast::new(error));
        return;
    };
    if ui.forms.refusal.borrow().is_some() {
        return;
    }
    let toast = Toast::new(text);
    let shown = Rc::downgrade(&ui.forms.refusal);
    toast.connect_dismissed(move |_| {
        if let Some(shown) = shown.upgrade() {
            shown.borrow_mut().take();
        }
    });
    ui.forms.refusal.replace(Some(toast.clone()));
    ui.toasts.add_toast(toast);
}
