//! The accessibility problems in the Review panel: a card for each kind, with its places. The
//! place that is open is shown in the document and has what solves it.
use super::*;
use wordcraft_gnome::accessibility_check::{self as check, Fix, MOST_PLACES, Place, Problem, Rule};

#[derive(Default)]
pub(super) struct Shown {
    problems: RefCell<Vec<Problem>>,
    open: RefCell<Option<(Rule, usize)>>,
}
impl Shown {
    pub(super) fn forget(&self) {
        self.problems.borrow_mut().clear();
        self.open.take();
    }
}

fn words(rule: Rule) -> (&'static str, &'static str) {
    match rule {
        Rule::Description => (
            wordcraft_gnome::t!("Images without a Description"),
            wordcraft_gnome::t!("A screen reader can't say what they show."),
        ),
        Rule::HeaderRow => (
            wordcraft_gnome::t!("Tables without a Header Row"),
            wordcraft_gnome::t!(
                "Without it, a screen reader can't say which column each cell is in."
            ),
        ),
        Rule::Contrast => (
            wordcraft_gnome::t!("Text That Is Hard to Read"),
            wordcraft_gnome::t!("Its color is too close to the one behind it."),
        ),
        Rule::LooksLikeHeading => (
            wordcraft_gnome::t!("Headings without a Style"),
            wordcraft_gnome::t!(
                "They look like headings but aren't in the navigation panel. Give them a heading style."
            ),
        ),
        Rule::HeadingOrder => (
            wordcraft_gnome::t!("Skipped Heading Levels"),
            wordcraft_gnome::t!("Use the next level, so that no step is missing."),
        ),
        Rule::LinkText => (
            wordcraft_gnome::t!("Links That Don't Say Where They Go"),
            wordcraft_gnome::t!("Someone who goes from link to link only hears their text."),
        ),
        Rule::Title => (
            wordcraft_gnome::t!("The Document Has No Title"),
            wordcraft_gnome::t!(
                "A screen reader says it first when the file or its PDF is opened."
            ),
        ),
        Rule::EmptyCells => (
            wordcraft_gnome::t!("Empty Rows or Columns"),
            wordcraft_gnome::t!(
                "They sound like the end of the table. Use the margins of the cells for spacing."
            ),
        ),
        Rule::MergedCells => (
            wordcraft_gnome::t!("Merged Cells"),
            wordcraft_gnome::t!("A screen reader can lose its place in them."),
        ),
        Rule::Floating => (
            wordcraft_gnome::t!("Objects outside the Text"),
            wordcraft_gnome::t!("It isn't clear when a screen reader should read them."),
        ),
        Rule::EmptyParagraphs => (
            wordcraft_gnome::t!("Space Made with Empty Paragraphs"),
            wordcraft_gnome::t!(
                "A screen reader says each one. Use the paragraph spacing instead."
            ),
        ),
    }
}

/// Show what the check finds now. Returns whether it found anything.
pub(super) fn refresh(ui: &Rc<Ui>, shown: &Shown, content: &gtk::Box) -> bool {
    let Some(problems) = ui
        .current
        .borrow_mut()
        .as_mut()
        .map(|d| check::check(&mut d.session))
    else {
        return false;
    };
    let any = !problems.is_empty();
    // The same cards stay, so that what is being written in one is not lost.
    if *shown.problems.borrow() != problems || any != has_cards(content) {
        shown.problems.replace(problems);
        draw(ui, shown, content);
    }
    any
}

fn has_cards(content: &gtk::Box) -> bool {
    content
        .first_child()
        .is_some_and(|card| card.widget_name().starts_with("accessibility-"))
}

fn draw(ui: &Rc<Ui>, shown: &Shown, content: &gtk::Box) {
    clear_box(content);
    for problem in shown.problems.borrow().iter() {
        let open = shown
            .open
            .borrow()
            .and_then(|(rule, at)| (rule == problem.rule).then_some(at));
        content.append(&card(ui, problem, open));
    }
}

fn label(text: &str, class: Option<&str>) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_xalign(0.);
    label.set_max_width_chars(1);
    label.set_hexpand(true);
    if let Some(class) = class {
        label.add_css_class(class);
    }
    label
}

fn card(ui: &Rc<Ui>, problem: &Problem, open: Option<usize>) -> gtk::Box {
    let (title, reason) = words(problem.rule);
    let card = gtk::Box::new(gtk::Orientation::Vertical, 5);
    card.set_widget_name(&format!("accessibility-{}", problem.rule.id()));
    card.add_css_class("comment-thread");
    card.set_margin_top(2);
    card.set_margin_bottom(2);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 5);
    body.set_margin_top(8);
    body.set_margin_bottom(8);
    body.set_margin_start(6);
    body.set_margin_end(6);
    body.append(&label(title, Some("heading")));
    body.append(&label(reason, Some("dim-label")));
    let whole = problem.places.iter().any(|place| place.range.is_none());
    for (at, place) in problem.places.iter().enumerate().take(MOST_PLACES) {
        if !whole {
            body.append(&place_row(ui, problem.rule, at, place, open == Some(at)));
        }
        if whole || open == Some(at) {
            body.append(&fixes(ui, problem.rule, at, place));
        }
    }
    let more = problem.places.len().saturating_sub(MOST_PLACES);
    if more > 0 {
        let text = wordcraft_gnome::i18n::interpolate(
            wordcraft_gnome::t!("And {count} more"),
            &[("count", more.to_string())],
        );
        body.append(&label(&text, Some("dim-label")));
    }
    card.append(&body);
    card
}

fn place_row(ui: &Rc<Ui>, rule: Rule, at: usize, place: &Place, open: bool) -> gtk::Button {
    let page = place.range.as_ref().and_then(|(start, _)| {
        let mut current = ui.current.borrow_mut();
        current.as_mut()?.session.layout().page_of(start)
    });
    let page = page.map(|page| {
        wordcraft_gnome::i18n::interpolate(
            wordcraft_gnome::t!("Page {number}"),
            &[("number", (page + 1).to_string())],
        )
    });
    let text = match (place.text.as_str(), page) {
        ("", Some(page)) => page,
        ("", None) => "…".into(),
        (text, Some(page)) => format!("{text} · {page}"),
        (text, None) => text.into(),
    };
    let row = gtk::Button::new();
    row.add_css_class("flat");
    row.set_widget_name(&format!("accessibility-place-{}-{at}", rule.id()));
    let shown = label(&text, open.then_some("accent"));
    shown.set_lines(2);
    shown.set_ellipsize(gtk::pango::EllipsizeMode::End);
    row.set_child(Some(&shown));
    accessible_name(&row, &text);
    let weak = Rc::downgrade(ui);
    row.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) {
            show_place(&ui, rule, at);
        }
    });
    row
}

/// Go to a place and offer what solves it.
fn show_place(ui: &Rc<Ui>, rule: Rule, at: usize) {
    let Some(panel) = ui.review.borrow().as_ref().cloned() else {
        return;
    };
    let place = {
        let problems = panel.accessibility.problems.borrow();
        let problem = problems.iter().find(|problem| problem.rule == rule);
        problem.and_then(|problem| problem.places.get(at)).cloned()
    };
    let Some(place) = place else { return };
    let went = ui
        .current
        .borrow_mut()
        .as_mut()
        .map(|d| check::go(&mut d.session, &place));
    if let Some(Err(e)) = went {
        ui.toasts.add_toast(toast(&e));
        return;
    }
    panel.accessibility.open.replace(Some((rule, at)));
    refresh_selection(ui);
    caret_ensure_visible(ui);
    draw(ui, &panel.accessibility, &panel.content);
    // The rows were made again: the focus goes on where it was, or to what is to be written.
    let entry = find_widget(&panel.content, "accessibility-entry");
    let row = find_widget(
        &panel.content,
        &format!("accessibility-place-{}-{at}", rule.id()),
    );
    if let Some(widget) = entry.or(row) {
        widget.grab_focus();
    }
}

fn solve(ui: &Rc<Ui>, rule: Rule, at: usize, place: &Place, fix: &Fix) {
    if !tools_change(ui, |s| check::fix(s, place, fix)) {
        return;
    }
    let Some(panel) = ui.review.borrow().as_ref().cloned() else {
        return;
    };
    panel.accessibility.open.take();
    let any = refresh(ui, &panel.accessibility, &panel.content);
    let next = panel
        .accessibility
        .problems
        .borrow()
        .iter()
        .find(|problem| problem.rule == rule)
        .map(|problem| at.min(problem.places.len() - 1));
    match next {
        // One after another, without going back to the list.
        Some(next) => show_place(ui, rule, next),
        None if any => {
            panel.content.child_focus(gtk::DirectionType::TabForward);
        }
        None => {
            panel.refresh_soon();
            panel.filter.grab_focus();
        }
    }
}

/// The ways to solve one place from here. The rest need the text itself to change.
fn fixes(ui: &Rc<Ui>, rule: Rule, at: usize, place: &Place) -> gtk::Box {
    let fixes = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let protected = ui
        .current
        .borrow()
        .as_ref()
        .is_none_or(|d| wordcraft_engine::cmd::protect::enforced(&d.session.doc));
    fixes.set_sensitive(!protected);
    let button = |text: &str, name: &str| {
        let button = gtk::Button::with_label(text);
        button.set_widget_name(name);
        fixes.append(&button);
        button
    };
    let on_click = |button: &gtk::Button, fix: Fix| {
        let (weak, place) = (Rc::downgrade(ui), place.clone());
        button.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) {
                solve_soon(&ui, rule, at, &place, fix.clone());
            }
        });
    };
    type Write = fn(String) -> Fix;
    let written: Option<(&str, Write)> = match rule {
        Rule::Description => Some((wordcraft_gnome::t!("Describe what it shows"), Fix::Describe)),
        Rule::Title => Some((wordcraft_gnome::t!("Title of the document"), Fix::Name)),
        _ => None,
    };
    if let Some((hint, write)) = written {
        let entry = gtk::Entry::new();
        entry.set_widget_name(if rule == Rule::Title {
            "accessibility-title-entry"
        } else {
            "accessibility-entry"
        });
        entry.set_placeholder_text(Some(hint));
        accessible_name(&entry, hint);
        fixes.append(&entry);
        let save = button(wordcraft_gnome::t!("Save"), "accessibility-save");
        save.set_sensitive(false);
        let button = save.downgrade();
        entry.connect_changed(move |entry| {
            if let Some(button) = button.upgrade() {
                button.set_sensitive(!entry.text().trim().is_empty());
            }
        });
        let button = save.downgrade();
        entry.connect_activate(move |_| {
            if let Some(button) = button.upgrade().filter(|b| b.is_sensitive()) {
                button.emit_clicked();
            }
        });
        let (weak, place) = (Rc::downgrade(ui), place.clone());
        save.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) {
                solve_soon(&ui, rule, at, &place, write(entry.text().into()));
            }
        });
    }
    match rule {
        Rule::Description => on_click(
            &button(
                wordcraft_gnome::t!("Mark as Decorative"),
                "accessibility-fix-decorative",
            ),
            Fix::Decorative,
        ),
        Rule::HeaderRow => on_click(
            &button(
                wordcraft_gnome::t!("Use the First Row"),
                "accessibility-fix-header-row",
            ),
            Fix::UseHeaderRow,
        ),
        Rule::Floating => on_click(
            &button(
                wordcraft_gnome::t!("Place in Line with the Text"),
                "accessibility-fix-in-line",
            ),
            Fix::InLine,
        ),
        _ => {}
    }
    fixes
}

/// The pressed button goes away with its card, so its own handler ends first.
fn solve_soon(ui: &Rc<Ui>, rule: Rule, at: usize, place: &Place, fix: Fix) {
    let (weak, place) = (Rc::downgrade(ui), place.clone());
    glib::idle_add_local_once(move || {
        if let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) {
            solve(&ui, rule, at, &place, &fix);
        }
    });
}
