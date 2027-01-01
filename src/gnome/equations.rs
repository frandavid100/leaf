//! The window to write an equation, with what it looks like while it is written.
use super::equation_palette::{Addition, ink, palette};
use super::*;
use wordcraft_gnome::equations::{self, EMPTY_BOX, Equation, Notation};

/// Pixels for each point of the equation: one and a half times its size on the page.
const PREVIEW: f32 = 2.0;
const PREVIEW_HEIGHT: i32 = 132;

struct Editor {
    input: gtk::TextView,
    preview: gtk::Picture,
    message: gtk::Label,
    own_line: gtk::CheckButton,
    apply: gtk::Button,
    /// UnicodeMath and LaTeX.
    notations: [gtk::ToggleButton; 2],
    notation: Cell<Notation>,
    original: Option<Equation>,
    /// A change made by the window itself, not by the person.
    busy: Cell<bool>,
}

impl Editor {
    fn text(&self) -> String {
        let buffer = self.input.buffer();
        let (start, end) = buffer.bounds();
        buffer.text(&start, &end, false).into()
    }

    /// Change the text in a way that Undo takes back.
    fn replace(&self, text: &str) {
        let buffer = self.input.buffer();
        self.busy.set(true);
        buffer.begin_user_action();
        let (mut start, mut end) = buffer.bounds();
        buffer.delete(&mut start, &mut end);
        buffer.insert(&mut start, text);
        buffer.end_user_action();
        self.busy.set(false);
    }

    fn show_notation(&self, notation: Notation) {
        self.notation.set(notation);
        self.busy.set(true);
        self.notations[usize::from(notation == Notation::Latex)].set_active(true);
        self.busy.set(false);
    }

    fn can_write(&self, notation: Notation) -> bool {
        self.original
            .as_ref()
            .is_none_or(|old| old.text(notation).is_some())
    }

    /// What the person has just written may be in the other notation.
    fn recognize(&self) {
        if self.notation.get() == Notation::UnicodeMath
            && equations::looks_like_latex(&self.text())
            && self.can_write(Notation::Latex)
        {
            self.show_notation(Notation::Latex);
        }
    }

    /// `\alpha` is α in UnicodeMath too. Whether there was any.
    fn write_signs(&self) -> bool {
        let buffer = self.input.buffer();
        let mut found = false;
        while self.notation.get() == Notation::UnicodeMath
            && let Some((start, end, sign)) = equations::named_sign(&self.text())
        {
            self.busy.set(true);
            buffer.begin_user_action();
            let mut from = buffer.iter_at_offset(start as i32);
            let mut to = buffer.iter_at_offset(end as i32);
            buffer.delete(&mut from, &mut to);
            buffer.insert(&mut from, &sign.to_string());
            buffer.end_user_action();
            self.busy.set(false);
            found = true;
        }
        found
    }

    fn change_notation(&self, to: Notation) {
        let from = self.notation.get();
        if from == to {
            return;
        }
        let text = self.text();
        let untouched = self
            .original
            .as_ref()
            .filter(|old| old.text(from) == Some(&text));
        let converted = match untouched {
            Some(old) => old.text(to).map(String::from),
            None => equations::convert(&text, from, to),
        };
        // Or it was in the other notation already.
        let as_it_is = text.trim().is_empty() || equations::draw(&text, to, true, 0.2).is_ok();
        match converted {
            Some(converted) => self.replace(&converted),
            None if as_it_is => {}
            None => {
                self.show_notation(from);
                self.say(
                    wordcraft_gnome::t!("This cannot be written in the other notation as it is."),
                    true,
                );
                return;
            }
        }
        self.show_notation(to);
        self.update();
    }

    fn say(&self, message: &str, wrong: bool) {
        self.message.set_text(message);
        let (on, off) = if wrong {
            ("error", "dim-label")
        } else {
            ("dim-label", "error")
        };
        self.message.add_css_class(on);
        self.message.remove_css_class(off);
    }

    /// The picture, the message and whether it can be inserted, after any change.
    fn update(&self) {
        let (text, notation) = (self.text(), self.notation.get());
        let density = self.input.scale_factor();
        let drawn = equations::draw(
            &text,
            notation,
            self.own_line.is_active(),
            PREVIEW * density as f32,
        );
        let fault = equations::validate(&text, notation).err();
        // An equation of a file may have empty boxes already.
        let kept = drawn.is_ok()
            && self
                .original
                .as_ref()
                .and_then(|old| old.text(notation))
                .is_some_and(|old| old.contains(EMPTY_BOX));
        self.apply.set_sensitive(fault.is_none() || kept);
        if text.trim().is_empty() {
            self.preview.set_paintable(None::<&gdk::Paintable>);
            self.say(
                match notation {
                    Notation::UnicodeMath => {
                        wordcraft_gnome::t!("For example: (a+b)/(c+d), x^2, x_1, √(x)")
                    }
                    Notation::Latex => {
                        wordcraft_gnome::t!("For example: \\frac{a+b}{c+d}, x^2, x_1, \\sqrt{x}")
                    }
                },
                false,
            );
            return;
        }
        // While it is being written, the last picture stays, paler.
        self.preview
            .set_opacity(if drawn.is_ok() { 1.0 } else { 0.35 });
        if let Ok(image) = drawn {
            self.preview.set_paintable(ink(image, density).as_ref());
        }
        match fault {
            Some(fault) => self.say(&fault.message, !fault.pending),
            None => self.say("", false),
        }
    }

    /// Select the next slot, or the one before. Without any, there is nothing to do.
    fn next_box(&self, backwards: bool) -> bool {
        let text = self.text();
        let boxes: Vec<i32> = text
            .chars()
            .enumerate()
            .filter(|(_, c)| *c == EMPTY_BOX)
            .map(|(i, _)| i as i32)
            .collect();
        let buffer = self.input.buffer();
        let (from, to) = buffer.selection_bounds().unwrap_or_else(|| {
            let caret = buffer.iter_at_mark(&buffer.get_insert());
            (caret, caret)
        });
        let found = if backwards {
            let before = boxes.iter().rev().find(|i| **i < from.offset());
            before.or(boxes.last())
        } else {
            let after = boxes.iter().find(|i| **i >= to.offset());
            after.or(boxes.first())
        };
        let Some(found) = found else { return false };
        self.select(*found, found + 1);
        true
    }

    fn select(&self, from: i32, to: i32) {
        let buffer = self.input.buffer();
        buffer.select_range(&buffer.iter_at_offset(to), &buffer.iter_at_offset(from));
        self.input.scroll_mark_onscreen(&buffer.get_insert());
    }

    /// Put a structure or a sign at the cursor. What is selected goes into its first slot.
    fn add(&self, addition: &Addition) {
        let mut new = addition.text(self.notation.get()).to_owned();
        let buffer = self.input.buffer();
        let (mut start, mut end) = buffer.selection_bounds().unwrap_or_else(|| {
            let caret = buffer.iter_at_mark(&buffer.get_insert());
            (caret, caret)
        });
        let selected = buffer.text(&start, &end, false);
        let before = {
            let mut before = start;
            before.backward_char().then(|| before.char())
        };
        let follows = before.is_some_and(|c| c.is_alphanumeric() || ")]}".contains(c));
        let starts_with_box = new.starts_with(EMPTY_BOX);
        if !selected.is_empty() && selected != EMPTY_BOX.to_string() {
            // A power of several things is a power of them all.
            let whole = match self.notation.get() {
                _ if !starts_with_box || selected.chars().count() == 1 => selected.to_string(),
                Notation::Latex => format!("{{{selected}}}"),
                Notation::UnicodeMath => format!("({selected})"),
            };
            new = new.replacen(EMPTY_BOX, &whole, 1);
        } else if selected.is_empty()
            && follows
            && ['^', '_']
                .iter()
                .any(|c| new.starts_with(&format!("{EMPTY_BOX}{c}")))
        {
            // The power is of what is written before it.
            new.remove(0);
        }
        if before.is_some_and(char::is_alphabetic) && new.starts_with(char::is_alphabetic) {
            new.insert(0, ' ');
        }
        let from = start.offset();
        self.busy.set(true);
        buffer.begin_user_action();
        buffer.delete(&mut start, &mut end);
        buffer.insert(&mut start, &new);
        buffer.end_user_action();
        self.busy.set(false);
        let length = new.chars().count() as i32;
        match new.chars().position(|c| c == EMPTY_BOX) {
            Some(slot) => self.select(from + slot as i32, from + slot as i32 + 1),
            None => self.select(from + length, from + length),
        }
        self.update();
        self.input.grab_focus();
    }
}

fn paper(preview: &gtk::Picture) -> gtk::Box {
    let paper = gtk::Box::new(gtk::Orientation::Vertical, 0);
    paper.add_css_class("card");
    preview.add_css_class("equation-ink");
    paper.set_size_request(-1, PREVIEW_HEIGHT);
    preview.set_content_fit(gtk::ContentFit::ScaleDown);
    preview.set_vexpand(true);
    preview.set_size_request(-1, PREVIEW_HEIGHT - 24);
    preview.set_margin_top(12);
    preview.set_margin_bottom(12);
    preview.set_margin_start(12);
    preview.set_margin_end(12);
    paper.append(preview);
    paper
}

/// The style sheet needs to know which ink is seen.
fn follow_style(window: &adw::Dialog) {
    let style = adw::StyleManager::default();
    let set = |window: &adw::Dialog, dark| {
        if dark {
            window.add_css_class("equation-dark");
        } else {
            window.remove_css_class("equation-dark");
        }
    };
    set(window, style.is_dark());
    let weak = window.downgrade();
    let handler = style.connect_dark_notify(move |style| {
        if let Some(window) = weak.upgrade() {
            set(&window, style.is_dark());
        }
    });
    let handler = Cell::new(Some(handler));
    window.connect_closed(move |_| {
        if let Some(handler) = handler.take() {
            adw::StyleManager::default().disconnect(handler);
        }
    });
}

pub(super) fn show_equation(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    let (original, selected) = match ui.current.borrow().as_ref() {
        Some(d) => (
            equations::target(&d.session),
            equations::selected_text(&d.session),
        ),
        None => return,
    };
    let (window, root, apply) =
        reference_window(parent, wordcraft_gnome::t!("Equation"), original.is_none());
    window.set_content_width(560);
    window.set_widget_name("equation-dialog");
    follow_style(&window);
    let preview = gtk::Picture::new();
    preview.set_widget_name("equation-preview");
    accessible_name(&preview, wordcraft_gnome::t!("Preview"));
    root.append(&paper(&preview));

    if let Some(old) = original.as_ref().filter(|old| !old.editable()) {
        let density = parent.scale_factor();
        let image = old.draw(PREVIEW * density as f32);
        preview.set_paintable(image.and_then(|image| ink(image, density)).as_ref());
        let reason = gtk::Label::new(Some(wordcraft_gnome::t!(
            "This equation has something that the editor cannot write, so it can only be kept as it is."
        )));
        reason.set_wrap(true);
        reason.set_xalign(0.0);
        root.append(&reason);
        apply.set_sensitive(false);
        window.present(Some(parent));
        return;
    }

    let input = gtk::TextView::new();
    input.set_widget_name("equation-input");
    input.set_monospace(true);
    input.set_wrap_mode(gtk::WrapMode::WordChar);
    input.set_accepts_tab(false);
    input.set_left_margin(9);
    input.set_right_margin(9);
    input.set_top_margin(9);
    input.set_bottom_margin(9);
    input.buffer().set_enable_undo(true);
    accessible_name(&input, wordcraft_gnome::t!("Mathematical Expression"));
    let message = gtk::Label::new(None);
    message.set_widget_name("equation-message");
    message.set_wrap(true);
    message.set_xalign(0.0);
    message.add_css_class("caption");
    let own_line = gtk::CheckButton::with_label(wordcraft_gnome::t!("Display on Its Own Line"));
    own_line.set_widget_name("equation-own-line");
    own_line.set_active(original.as_ref().is_some_and(|old| old.display));
    let notations = ["UnicodeMath", "LaTeX"].map(gtk::ToggleButton::with_label);
    notations[1].set_group(Some(&notations[0]));
    let preferred = if wordcraft_gnome::preferences::equations_in_latex() {
        Notation::Latex
    } else {
        Notation::UnicodeMath
    };
    let editor = Rc::new(Editor {
        input,
        preview,
        message,
        own_line,
        apply: apply.clone(),
        notations,
        notation: Cell::new(preferred),
        original,
        busy: Cell::new(false),
    });

    let weak = Rc::downgrade(&editor);
    root.append(&palette(parent.scale_factor(), move |addition| {
        if let Some(editor) = weak.upgrade() {
            editor.add(addition);
        }
    }));

    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let label = gtk::Label::new(Some(wordcraft_gnome::t!("Mathematical Expression")));
    label.set_mnemonic_widget(Some(&editor.input));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    heading.append(&label);
    let choice = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    choice.add_css_class("linked");
    choice.update_property(&[gtk::accessible::Property::Label(wordcraft_gnome::t!(
        "Notation"
    ))]);
    for (button, notation) in editor
        .notations
        .iter()
        .zip([Notation::UnicodeMath, Notation::Latex])
    {
        button.set_widget_name(match notation {
            Notation::UnicodeMath => "equation-unicodemath",
            Notation::Latex => "equation-latex",
        });
        if !editor.can_write(notation) {
            button.set_sensitive(false);
            button.set_tooltip_text(Some(wordcraft_gnome::t!(
                "This notation cannot say all that this equation has."
            )));
        }
        let weak = Rc::downgrade(&editor);
        button.connect_toggled(move |button| {
            let Some(editor) = weak.upgrade() else { return };
            if button.is_active() && !editor.busy.get() {
                editor.change_notation(notation);
                editor.input.grab_focus();
            }
        });
        choice.append(button);
    }
    heading.append(&choice);
    root.append(&heading);

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_min_content_height(64);
    scroll.set_max_content_height(140);
    scroll.set_propagate_natural_height(true);
    scroll.add_css_class("card");
    scroll.add_css_class("equation-text");
    scroll.set_child(Some(&editor.input));
    root.append(&scroll);
    root.append(&editor.message);
    root.append(&editor.own_line);

    if !editor.can_write(preferred) {
        editor.notation.set(match preferred {
            Notation::Latex => Notation::UnicodeMath,
            Notation::UnicodeMath => Notation::Latex,
        });
    }
    let notation = editor.notation.get();
    editor.show_notation(notation);
    let start = match &editor.original {
        Some(old) => old.text(notation).unwrap_or_default().to_owned(),
        None => selected.unwrap_or_default(),
    };
    let buffer = editor.input.buffer();
    buffer.set_text(&start);
    editor.recognize();
    buffer.place_cursor(&buffer.end_iter());
    editor.update();

    let weak = Rc::downgrade(&editor);
    buffer.connect_changed(move |_| {
        if let Some(editor) = weak.upgrade().filter(|editor| !editor.busy.get()) {
            editor.recognize();
            editor.update();
            if equations::named_sign(&editor.text()).is_some() {
                // GTK is still in the middle of the change.
                let weak = Rc::downgrade(&editor);
                glib::idle_add_local_once(move || {
                    if let Some(editor) = weak.upgrade()
                        && editor.write_signs()
                    {
                        editor.update();
                    }
                });
            }
        }
    });
    let weak = Rc::downgrade(&editor);
    editor.own_line.connect_toggled(move |_| {
        if let Some(editor) = weak.upgrade() {
            editor.update();
        }
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(&editor);
    keys.connect_key_pressed(move |_, key, _, modifiers| {
        let Some(editor) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        let plain = !modifiers.intersects(
            gdk::ModifierType::SHIFT_MASK
                | gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::ALT_MASK,
        );
        let handled = match key {
            gdk::Key::Return | gdk::Key::KP_Enter if plain => {
                if editor.apply.is_sensitive() {
                    editor.apply.emit_clicked();
                }
                true
            }
            gdk::Key::Tab if plain => editor.next_box(false),
            gdk::Key::ISO_Left_Tab => editor.next_box(true),
            _ => false,
        };
        if handled {
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    editor.input.add_controller(keys);

    let weak = Rc::downgrade(&editor);
    reference_apply(ui, &window, &root, &apply, move |s| {
        let Some(editor) = weak.upgrade() else {
            return Ok(());
        };
        let notation = editor.notation.get();
        equations::apply(s, &editor.text(), notation, editor.own_line.is_active())?;
        let _ = wordcraft_gnome::preferences::set_equations_in_latex(notation == Notation::Latex);
        Ok(())
    });
    // The last row is for what fails on applying, which is almost never.
    if let Some(error) = root.last_child().and_downcast::<gtk::Label>() {
        error.set_visible(false);
        error.connect_label_notify(|error| error.set_visible(!error.text().is_empty()));
    }
    editor.input.grab_focus();
    // The window keeps what its widgets only point to.
    window.connect_closed(move |_| {
        let _ = &editor;
    });
}
