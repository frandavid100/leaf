//! Native inline picture controls and cancellable file selection.
use super::*;

pub(super) fn picture_properties_target(s: &Session) -> Option<(Pos, f32, f32)> {
    pictures::selected(s).or_else(|| {
        let caption = wordcraft_gnome::captions::at(&s.doc, &s.sel.focus)?;
        if caption.pos.story != s.sel.focus.story || caption.pos.path != s.sel.focus.path {
            return None;
        }
        let wordcraft_gnome::captions::Target::Image(pos) = caption.owner else {
            return None;
        };
        match s.doc.para_at(&pos)?.object_at(pos.off)? {
            wordcraft_doc::para::InlineObject::Image { w, h, .. } => Some((pos, *w, *h)),
            _ => None,
        }
    })
}

/// Wrapping and horizontal position, which are separate properties of the image.
struct PlacementControls {
    choice: gtk::DropDown,
    wraps: Vec<(gtk::ToggleButton, &'static str)>,
    aligns: Vec<(gtk::ToggleButton, &'static str)>,
    wrap_note: gtk::Label,
    position_note: gtk::Label,
}
impl PlacementControls {
    fn sync(&self, float: Option<&wordcraft_doc::para::Float>) {
        let wrap = float.and_then(pictures::wrap_name);
        for (button, name) in &self.wraps {
            button.set_active(wrap == Some(*name));
        }
        let index = pictures::WRAPS.iter().position(|w| Some(*w) == wrap);
        self.choice
            .set_selected(index.map_or(gtk::INVALID_LIST_POSITION, |index| index as u32));
        self.wrap_note
            .set_visible(float.is_some() && wrap.is_none());
        let align = float.and_then(pictures::alignment);
        let inline = wrap == Some("inline");
        for (button, name) in &self.aligns {
            button.set_active(align == Some(*name));
            button.set_sensitive(float.is_some() && !inline);
        }
        self.position_note
            .set_visible(float.is_some() && align.is_none());
        self.position_note.set_label(if inline {
            wordcraft_gnome::t!(
                "This image is in line with the text and follows its paragraph alignment. Choose another text wrapping to position it."
            )
        } else {
            wordcraft_gnome::t!("This image has its own position. Choose a side to align it.")
        });
    }
}

/// The image border's native controls; the document stays the only stored state.
struct BorderControls {
    style: gtk::DropDown,
    width: gtk::SpinButton,
    color: Rc<InlineColor>,
    sample: Rc<Cell<gdk::RGBA>>,
    button: gtk::MenuButton,
}

pub(super) struct PicturePopover {
    pub(super) ui: std::rc::Weak<Ui>,
    pub(super) pop: gtk::Popover,
    pub(super) context: gtk::Box,
    pub(super) insert: gtk::Button,
    pub(super) width: gtk::SpinButton,
    pub(super) height: gtk::SpinButton,
    spacing: gtk::SpinButton,
    tones: [(pictures::Tone, gtk::SpinButton); 3],
    border: std::cell::OnceCell<BorderControls>,
    placement: std::cell::OnceCell<PlacementControls>,
    move_with_text: gtk::CheckButton,
    caption: gtk::CheckButton,
    pub(super) syncing: Cell<bool>,
    pub(super) target: RefCell<Option<(Pos, f32, f32)>>,
}
impl PicturePopover {
    pub(super) fn refresh(&self) {
        let target = self.ui.upgrade().and_then(|ui| {
            ui.current
                .borrow()
                .as_ref()
                .and_then(|d| picture_properties_target(&d.session))
        });
        self.context.set_sensitive(target.is_some());
        if target.is_none()
            && let Some(ui) = self.ui.upgrade()
        {
            subject_menu::leave(&ui, "image");
        }
        self.insert.set_label(if target.is_some() {
            wordcraft_gnome::t!("Insert Another Image…")
        } else {
            wordcraft_gnome::t!("Insert Image…")
        });
        self.syncing.set(true);
        let shown = self
            .ui
            .upgrade()
            .and_then(|ui| {
                let current = ui.current.borrow();
                let s = &current.as_ref()?.session;
                wordcraft_gnome::captions::for_target(
                    &s.doc,
                    &wordcraft_gnome::captions::Target::Image(target.as_ref()?.0.clone()),
                )
                .map(|c| c.visible)
            })
            .unwrap_or(false);
        self.caption.set_active(shown);
        if let Some(check) =
            find_widget(&self.context, "picture-decorative").and_downcast::<gtk::CheckButton>()
        {
            let on = self.ui.upgrade().is_some_and(|ui| {
                ui.current.borrow().as_ref().is_some_and(|d| {
                    target
                        .as_ref()
                        .and_then(|(p, _, _)| {
                            d.session
                                .doc
                                .para_at(p)
                                .and_then(|para| para.object_at(p.off))
                        })
                        .is_some_and(|o| o.is_decorative())
                })
            });
            check.set_active(on);
        }
        let body = target
            .as_ref()
            .is_some_and(|(p, _, _)| p.story == wordcraft_doc::StoryRef::Body);
        let writable = self.ui.upgrade().is_some_and(|u| {
            u.current
                .borrow()
                .as_ref()
                .is_some_and(|d| !wordcraft_engine::cmd::protect::enforced(&d.session.doc))
        });
        self.caption.set_sensitive(body && writable);
        self.caption
            .follow_tooltip((target.is_some() && !body).then_some(wordcraft_gnome::t!(
                "Captions are available in the document body."
            )));
        if let Some((_, w, h)) = &target {
            self.width.set_value(*w as f64 / units::points());
            self.height.set_value(*h as f64 / units::points());
        } else {
            self.width.set_text("");
            self.height.set_text("");
            self.spacing.set_text("");
            for (_, number) in &self.tones {
                number.set_text("");
            }
            self.move_with_text.set_active(false);
            if let Some(placement) = self.placement.get() {
                placement.sync(None);
            }
        }
        if let Some(ui) = self.ui.upgrade() {
            if let Some((percents, outline)) = ui.current.borrow().as_ref().and_then(|d| {
                let (p, _, _) = target.as_ref()?;
                let object = d.session.doc.para_at(p)?.object_at(p.off)?;
                Some((
                    pictures::Tone::ALL.map(|tone| pictures::tone_of(object, tone)),
                    pictures::outline_of(object),
                ))
            }) {
                for ((_, number), percent) in self.tones.iter().zip(percents) {
                    number.set_value(percent.unwrap_or(0.));
                }
                if let Some(border) = self.border.get() {
                    let style = pictures::border_style(outline.as_ref());
                    let index = pictures::BORDER_STYLES.iter().position(|s| *s == style);
                    border.style.set_selected(index.unwrap_or(0) as u32);
                    let width = outline.map_or(pictures::DEFAULT_BORDER, |o| o.points());
                    border.width.set_value(width as f64);
                    let color = outline.map_or(wordcraft_doc::props::Rgb::BLACK, |o| o.color);
                    border.color.sync(Some(&color.hex()));
                    if let Ok(color) =
                        gdk::RGBA::parse(format!("#{}", color.hex().trim_start_matches('#')))
                    {
                        border.sample.set(color);
                        border.button.child().inspect(|w| w.queue_draw());
                    }
                }
            }
            if let Some(float) = ui.current.borrow().as_ref().and_then(|d| {
                let (p, _, _) = target.as_ref()?;
                match d.session.doc.para_at(p)?.object_at(p.off)? {
                    wordcraft_doc::para::InlineObject::Image { float, .. } => Some(float.clone()),
                    _ => None,
                }
            }) {
                self.spacing.set_value(float.dist as f64 / units::points());
                if let Some(placement) = self.placement.get() {
                    placement.sync(Some(&float));
                }
                self.move_with_text
                    .set_active(wordcraft_engine::cmd::objects::moves_with_text(&float));
                self.move_with_text
                    .set_sensitive(float.wrap != wordcraft_doc::para::Wrap::Inline);
                self.move_with_text.follow_tooltip(
                    (float.wrap == wordcraft_doc::para::Wrap::Inline).then_some(
                        wordcraft_gnome::t!("Inline images move with the text automatically."),
                    ),
                );
            }
        }
        self.syncing.set(false);
        if let Some(ui) = self.ui.upgrade().filter(|_| target.is_some()) {
            drawings::sync_arrange(&ui, &self.context);
        }
        self.target.replace(target);
    }
    fn number_edit(
        &self,
        f: impl FnOnce(&mut Session) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.syncing.get() {
            return Ok(());
        }
        let ui = self.ui.upgrade().ok_or("Document closed")?;
        let mut failure = None;
        tools_change(&ui, |session| {
            if pictures::selected(session).is_none() {
                let (pos, _, _) = picture_properties_target(session)
                    .ok_or(wordcraft_gnome::t!("Select an Image"))?;
                pictures::select(session, &pos)?;
            }
            let result = f(session);
            if let Err(e) = &result {
                failure = Some(e.clone());
            }
            result
        });
        if let Some(e) = failure {
            return Err(e);
        }
        self.refresh();
        Ok(())
    }
    pub(super) fn execute(&self, f: impl FnOnce(&mut Session) -> Result<(), String>) {
        if let Some(ui) = self.ui.upgrade() {
            if tools_change(&ui, |s| {
                if pictures::selected(s).is_none() {
                    let (pos, _, _) = picture_properties_target(s)
                        .ok_or(wordcraft_gnome::t!("Select an Image"))?;
                    pictures::select(s, &pos)?;
                }
                f(s)
            }) {
                self.refresh();
                close_format_popover(&self.pop);
                if !ui.format_group.pinned.get() {
                    ui.document_box.grab_focus();
                    caret_ensure_visible(&ui);
                }
            }
        }
    }
}
fn finish_picture_change(ui: &Rc<Ui>) {
    if let Some(p) = ui.picture.borrow().as_ref() {
        p.refresh();
        close_format_popover(&p.pop);
    }
    ui.document_box.grab_focus();
    caret_ensure_visible(ui);
}
/// The new image has other proportions: let the user choose what happens to the size. The
/// document does not change until the choice is confirmed.
pub(super) fn choose_replacement_size(ui: &Rc<Ui>, path: std::path::PathBuf) {
    let Some(host) = ui.host.upgrade() else {
        return;
    };
    let identity = document_identity(ui);
    let target = ui
        .current
        .borrow()
        .as_ref()
        .and_then(|d| pictures::selected(&d.session));
    let dialog = adw::AlertDialog::new(
        Some(wordcraft_gnome::t!("Replace Image")),
        Some(wordcraft_gnome::t!(
            "The new image has different proportions. Choose its size."
        )),
    );
    dialog.set_widget_name("picture-replace-size");
    let options = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let mut choices: Vec<gtk::CheckButton> = Vec::new();
    // Same order as pictures::FITS.
    for (name, label) in pictures::FITS.into_iter().zip([
        wordcraft_gnome::t!("Keep the width and adapt the height"),
        wordcraft_gnome::t!("Fit inside the current size"),
        wordcraft_gnome::t!("Keep the current size and crop the edges"),
        wordcraft_gnome::t!("Use the original size of the new image"),
    ]) {
        let choice = gtk::CheckButton::with_label(label);
        choice.set_widget_name(&format!("picture-replace-{name}"));
        choice.set_group(choices.first());
        options.append(&choice);
        choices.push(choice);
    }
    choices[0].set_active(true);
    dialog.set_extra_child(Some(&options));
    dialog.add_response("cancel", wordcraft_gnome::t!("Cancel"));
    dialog.add_response("replace", wordcraft_gnome::t!("Replace"));
    dialog.set_response_appearance("replace", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("replace"));
    dialog.set_close_response("cancel");
    let weak = Rc::downgrade(ui);
    dialog.connect_response(Some("replace"), move |_, _| {
        let Some(ui) = weak.upgrade() else { return };
        let unchanged = !ui.closed.get()
            && document_identity(&ui) == identity
            && ui
                .current
                .borrow()
                .as_ref()
                .and_then(|d| pictures::selected(&d.session))
                == target;
        if !unchanged {
            ui.toasts.add_toast(toast(wordcraft_gnome::t!(
                "The document has changed; choose the image again"
            )));
            return;
        }
        let fit = choices.iter().position(|c| c.is_active()).unwrap_or(0);
        if tools_change(&ui, |s| pictures::replace(s, &path, pictures::FITS[fit])) {
            finish_picture_change(&ui);
        }
    });
    dialog.present(Some(&host.window));
}
/// Save the selected picture's own file, without the crop or effects of the document.
pub(super) fn save_picture(ui: &Rc<Ui>, parent: &ApplicationWindow) {
    let file = match ui.current.borrow().as_ref() {
        Some(doc) => pictures::file(&doc.session),
        None => return,
    };
    let (bytes, extension) = match file {
        Ok(file) => file,
        Err(error) => {
            ui.toasts.add_toast(toast(&error));
            return;
        }
    };
    let dialog = gtk::FileDialog::new();
    dialog.set_modal(true);
    dialog.set_title(wordcraft_gnome::t!("Save Image"));
    let name = format!("{}.{extension}", wordcraft_gnome::t!("Image"));
    dialog.set_initial_name(Some(&name));
    let weak = Rc::downgrade(ui);
    dialog.save(Some(parent), None::<&gio::Cancellable>, move |result| {
        let Some(ui) = weak.upgrade().filter(|ui| !ui.closed.get()) else {
            return;
        };
        let Ok(file) = result else { return };
        // GIO can empty the file already there when the disk is full, so it only writes to
        // places without a path, such as a server.
        let saved = match file.path() {
            Some(path) => wordcraft_gnome::saving::replace_file(&path, &bytes),
            None => file
                .replace_contents(
                    &bytes,
                    None,
                    false,
                    gio::FileCreateFlags::NONE,
                    None::<&gio::Cancellable>,
                )
                .map(|_| ())
                .map_err(|e| e.to_string()),
        };
        let text = match saved {
            Ok(_) => wordcraft_gnome::t!("Image Saved").to_owned(),
            Err(error) => wordcraft_gnome::i18n::interpolate(
                wordcraft_gnome::t!("Could Not Save: {e}"),
                &[("e", error)],
            ),
        };
        ui.toasts.add_toast(toast(&text));
    });
}
pub(super) fn choose_picture(ui: &Rc<Ui>, parent: &ApplicationWindow, replace: bool) {
    let identity = document_identity(ui);
    let target = ui
        .current
        .borrow()
        .as_ref()
        .and_then(|d| pictures::selected(&d.session));
    let dialog = gtk::FileDialog::new();
    dialog.set_modal(true);
    dialog.set_title(if replace {
        wordcraft_gnome::t!("Replace Image")
    } else {
        wordcraft_gnome::t!("Insert Image")
    });
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(wordcraft_gnome::t!(
        "Images (PNG, JPEG, GIF, WebP, BMP, TIFF)"
    )));
    for mime in [
        "image/png",
        "image/jpeg",
        "image/gif",
        "image/webp",
        "image/bmp",
        "image/tiff",
    ] {
        filter.add_mime_type(mime);
    }
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    dialog.set_filters(Some(&filters));
    let ui = ui.clone();
    dialog.open(
        Some(parent),
        None::<&gio::Cancellable>,
        glib::clone!(
            #[weak]
            ui,
            move |result| match result {
                Ok(file) => {
                    if ui.closed.get() || document_identity(&ui) != identity {
                        ui.toasts.add_toast(toast(wordcraft_gnome::t!(
                            "The document has changed; choose the image again"
                        )));
                        return;
                    }
                    let Some(path) = file.path() else {
                        ui.toasts
                            .add_toast(toast(wordcraft_gnome::t!("Choose a Local File")));
                        return;
                    };
                    if !replace {
                        if tools_change(&ui, |s| pictures::insert(s, &path)) {
                            finish_picture_change(&ui);
                        }
                        return;
                    }
                    let shape_changes = {
                        let current = ui.current.borrow();
                        let Some(d) = current.as_ref() else { return };
                        if pictures::selected(&d.session) != target {
                            return;
                        }
                        // An unreadable file falls through to the engine's own message.
                        std::fs::read(&path)
                            .ok()
                            .and_then(|b| wordcraft_render::image_size(&b))
                            .is_some_and(|size| {
                                pictures::replacement_changes_shape(&d.session, size)
                            })
                    };
                    if shape_changes {
                        choose_replacement_size(&ui, path);
                    } else if tools_change(&ui, |s| pictures::replace(s, &path, "width")) {
                        finish_picture_change(&ui);
                    }
                }
                Err(e)
                    if e.matches(gtk::DialogError::Cancelled)
                        || e.matches(gtk::DialogError::Dismissed) => {}
                Err(e) => ui.toasts.add_toast(toast(&e.to_string())),
            }
        ),
    );
}
fn install_placement(
    state: &Rc<PicturePopover>,
    choice: gtk::DropDown,
    wrap: &gtk::Box,
    position: &gtk::Box,
) {
    let note = |body: &gtk::Box, name: &str| {
        let note = gtk::Label::new(None);
        note.set_widget_name(name);
        note.set_wrap(true);
        note.set_max_width_chars(30);
        note.set_xalign(0.);
        note.add_css_class("dim-label");
        note.set_visible(false);
        body.append(&note);
        note
    };
    let heading = |body: &gtk::Box, text: &str| {
        let label = gtk::Label::new(Some(text));
        label.set_xalign(0.);
        body.append(&label);
    };
    let connect = |button: &gtk::ToggleButton, change: serde_json::Value| {
        let weak = Rc::downgrade(state);
        button.connect_toggled(move |button| {
            let Some(p) = weak.upgrade().filter(|p| !p.syncing.get()) else {
                return;
            };
            // Its partner in the group reports the change.
            if !button.is_active() {
                return;
            }
            let change = change.clone();
            if p.number_edit(move |s| pictures::arrange(s, &change))
                .is_err()
            {
                p.refresh();
            }
        });
    };
    heading(wrap, wordcraft_gnome::t!("Text Wrapping"));
    let mut wraps: Vec<(gtk::ToggleButton, &'static str)> = Vec::new();
    // Same order as pictures::WRAPS.
    for (name, (label, icon)) in pictures::WRAPS.into_iter().zip([
        (
            wordcraft_gnome::t!("In Line with Text"),
            "image-wrap-inline-symbolic",
        ),
        (
            wordcraft_gnome::t!("Text Around the Image"),
            "image-wrap-square-symbolic",
        ),
        (
            wordcraft_gnome::t!("Text Above and Below"),
            "image-wrap-top-bottom-symbolic",
        ),
        (
            wordcraft_gnome::t!("Behind the Text"),
            "image-wrap-behind-symbolic",
        ),
        (
            wordcraft_gnome::t!("In Front of the Text"),
            "image-wrap-front-symbolic",
        ),
    ]) {
        let button = gtk::ToggleButton::new();
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        content.append(&gtk::Image::from_icon_name(icon));
        content.append(&gtk::Label::new(Some(label)));
        button.set_child(Some(&content));
        button.add_css_class("flat");
        button.set_widget_name(&format!("picture-wrap-{name}"));
        accessible_name(&button, label);
        button.set_group(wraps.first().map(|(b, _)| b));
        connect(&button, serde_json::json!({"wrap":name}));
        wrap.append(&button);
        wraps.push((button, name));
    }
    let wrap_note = note(wrap, "picture-wrap-note");
    wrap_note.set_label(wordcraft_gnome::t!(
        "The text follows the outline of this image. Leaf keeps it until you choose another wrapping."
    ));
    heading(position, wordcraft_gnome::t!("Image Position"));
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("linked");
    row.set_homogeneous(true);
    let mut aligns: Vec<(gtk::ToggleButton, &'static str)> = Vec::new();
    for (name, label) in pictures::ALIGNMENTS.into_iter().zip([
        wordcraft_gnome::t!("Left"),
        wordcraft_gnome::t!("Center"),
        wordcraft_gnome::t!("Right"),
    ]) {
        let button = gtk::ToggleButton::with_label(label);
        button.set_hexpand(true);
        button.set_widget_name(&format!("picture-align-{name}"));
        button.set_group(aligns.first().map(|(b, _)| b));
        connect(&button, serde_json::json!({"align":name}));
        row.append(&button);
        aligns.push((button, name));
    }
    position.append(&row);
    let position_note = note(position, "picture-position-note");
    let weak = Rc::downgrade(state);
    choice.connect_selected_notify(move |choice| {
        let Some(p) = weak.upgrade().filter(|p| !p.syncing.get()) else {
            return;
        };
        let Some(wrap) = pictures::WRAPS.get(choice.selected() as usize) else {
            return;
        };
        let change = serde_json::json!({"wrap":wrap});
        if p.number_edit(move |s| pictures::arrange(s, &change))
            .is_err()
        {
            p.refresh();
        }
    });
    let _ = state.placement.set(PlacementControls {
        choice,
        wraps,
        aligns,
        wrap_note,
        position_note,
    });
}
fn install_border(ui: &Rc<Ui>, state: &Rc<PicturePopover>, body: &gtk::Box) {
    let row = |label: &str, control: &gtk::Widget| {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let l = gtk::Label::new(Some(label));
        l.set_hexpand(true);
        l.set_xalign(0.);
        row.append(&l);
        row.append(control);
        body.append(&row);
    };
    // Same order as pictures::BORDER_STYLES.
    let style = gtk::DropDown::from_strings(&[
        wordcraft_gnome::t!("No Border"),
        wordcraft_gnome::t!("Solid"),
        wordcraft_gnome::t!("Dashed"),
        wordcraft_gnome::t!("Dotted"),
        wordcraft_gnome::t!("Double"),
    ]);
    style.set_widget_name("picture-border-style");
    accessible_name(&style, wordcraft_gnome::t!("Image Border"));
    row(wordcraft_gnome::t!("Style"), style.upcast_ref());
    let width = gtk::SpinButton::with_range(0.25, 100., 0.25);
    width.set_digits(2);
    width.set_width_chars(5);
    width.set_valign(gtk::Align::Center);
    width.set_value(pictures::DEFAULT_BORDER as f64);
    width.set_widget_name("picture-border-width");
    accessible_name(&width, wordcraft_gnome::t!("Border Width (pt)"));
    row(wordcraft_gnome::t!("Border Width (pt)"), width.upcast_ref());
    let weak = Rc::downgrade(state);
    let color = embedded_color_chooser("picture-border-chooser", None, move |hex| {
        let Some(p) = weak.upgrade() else {
            return false;
        };
        let change = serde_json::json!({"color":hex});
        p.number_edit(move |s| pictures::border(s, &change)).is_ok()
    });
    // The palette opens apart, so the page only shows the color in use.
    let sample = Rc::new(Cell::new(gdk::RGBA::BLACK));
    let dot = gtk::DrawingArea::new();
    dot.set_content_width(20);
    dot.set_content_height(20);
    let shown = sample.clone();
    dot.set_draw_func(move |w, c, width, height| {
        let (x, y) = (width as f64 / 2., height as f64 / 2.);
        c.arc(x, y, x.min(y) - 1., 0., std::f64::consts::TAU);
        let fill = shown.get();
        c.set_source_rgb(fill.red().into(), fill.green().into(), fill.blue().into());
        let _ = c.fill_preserve();
        let edge = w.color();
        c.set_source_rgba(
            edge.red().into(),
            edge.green().into(),
            edge.blue().into(),
            0.3,
        );
        c.set_line_width(1.);
        let _ = c.stroke();
    });
    let button = gtk::MenuButton::new();
    button.add_css_class("flat");
    button.set_child(Some(&dot));
    button.set_widget_name("picture-border-color");
    accessible_name(&button, wordcraft_gnome::t!("Border Color"));
    let palette = gtk::Popover::new();
    palette.set_child(Some(&color.widget));
    button.set_popover(Some(&palette));
    row(wordcraft_gnome::t!("Color"), button.upcast_ref());
    let weak = Rc::downgrade(state);
    style.connect_selected_notify(move |style| {
        let Some(p) = weak.upgrade().filter(|p| !p.syncing.get()) else {
            return;
        };
        let Some(style) = pictures::BORDER_STYLES.get(style.selected() as usize) else {
            return;
        };
        let change = serde_json::json!({"style":style});
        // A failed edit already shows its message; the refresh restores the real state.
        if p.number_edit(move |s| pictures::border(s, &change))
            .is_err()
        {
            p.refresh();
        }
    });
    let weak = Rc::downgrade(state);
    bind_numeric(ui, &width, move |value| {
        let p = weak.upgrade().ok_or("Document closed")?;
        let change = serde_json::json!({"width":value});
        p.number_edit(move |s| pictures::border(s, &change))
    });
    let _ = state.border.set(BorderControls {
        style,
        width,
        color,
        sample,
        button,
    });
}
/// A number to write, without the buttons that make it wide.
fn plain_number(number: &gtk::SpinButton) {
    let mut child = number.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if widget.is::<gtk::Button>() {
            widget.set_visible(false);
        }
    }
}
pub(super) fn install_picture_controls(
    ui: &Rc<Ui>,
    parent: &ApplicationWindow,
    bar: &gtk::Box,
) -> (gtk::MenuButton, Rc<PicturePopover>) {
    let menu = gtk::MenuButton::new();
    format_menu_label(&menu, wordcraft_gnome::t!("Image"));
    menu.set_direction(gtk::ArrowType::Up);
    bar.append(&menu);
    let pop = gtk::Popover::new();
    pop.add_css_class("format-popover");
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_width_request(300);
    root.set_margin_top(8);
    root.set_margin_bottom(8);
    root.set_margin_start(8);
    root.set_margin_end(8);
    let header = format_popover_header(&pop, &root, wordcraft_gnome::t!("Image"), &ui.format_group);
    let insert = style_menu_button(wordcraft_gnome::t!("Insert Image…"));
    insert.set_widget_name("picture-insert");

    root.append(&insert);
    let context = gtk::Box::new(gtk::Orientation::Vertical, 8);
    context.set_widget_name("picture-context");
    root.append(&context);
    let caption = gtk::CheckButton::with_label(wordcraft_gnome::t!("Show Caption"));
    caption.set_widget_name("picture-show-caption");
    context.append(&caption);
    let decorative = gtk::CheckButton::with_label(wordcraft_gnome::t!("Mark as Decorative"));
    decorative.set_widget_name("picture-decorative");
    context.append(&decorative);
    let width = units::input(3.0, 1.0 / units::points(), 4000.0 / units::points());
    width.set_widget_name("picture-width");
    let height = units::input(1.5, 1.0 / units::points(), 4000.0 / units::points());
    height.set_widget_name("picture-height");
    // Both measures share a line. Corners keep the proportions and sides do not when the
    // image is dragged; here they are always kept.
    let size_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = gtk::Label::new(Some(wordcraft_gnome::t!("Size")));
    title.set_xalign(0.);
    title.set_hexpand(true);
    size_row.append(&title);
    for (label, n) in [
        (wordcraft_gnome::t!("Width"), &width),
        (wordcraft_gnome::t!("Height"), &height),
    ] {
        n.set_digits(2);
        n.set_width_chars(5);
        accessible_name(n, &units::label(label));
        n.set_tooltip_text(Some(&units::label(label)));
        plain_number(n);
        size_row.append(n);
    }
    size_row.insert_child_after(&gtk::Label::new(Some("×")), Some(&width));
    size_row.append(&gtk::Label::new(Some(units::name())));
    context.append(&size_row);
    let spacing = units::input(0.2, 0.0, 144.0 / units::points());
    spacing.set_digits(2);
    let spacing_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let label = gtk::Label::new(Some(&units::label(wordcraft_gnome::t!(
        "Space Around Image"
    ))));
    label.set_hexpand(true);
    label.set_xalign(0.0);
    spacing_row.append(&label);
    spacing_row.append(&spacing);
    context.append(&spacing_row);
    let move_with_text = gtk::CheckButton::with_label(wordcraft_gnome::t!("Move with Text"));
    move_with_text.set_widget_name("picture-move-with-text");
    context.append(&move_with_text);
    let original = style_menu_button(wordcraft_gnome::t!("Restore Original Size"));
    original.set_widget_name("picture-original");
    context.append(&original);
    let replace = style_menu_button(wordcraft_gnome::t!("Replace Image…"));
    replace.set_widget_name("picture-replace");
    context.append(&replace);
    let delete = style_menu_button(wordcraft_gnome::t!("Delete Image"));
    delete.set_widget_name("picture-delete");
    context.append(&delete);
    let mut last_transform = original.clone().upcast::<gtk::Widget>();
    for (title, id) in [
        (wordcraft_gnome::t!("Crop"), "image-crop"),
        (wordcraft_gnome::t!("Rotate Left"), "image-rotate-left"),
        (wordcraft_gnome::t!("Rotate"), "image-rotate-right"),
        (wordcraft_gnome::t!("Flip"), "image-flip-horizontal"),
        (
            wordcraft_gnome::t!("Flip Vertically"),
            "image-flip-vertical",
        ),
        (wordcraft_gnome::t!("Alternative Text…"), "image-alt"),
    ] {
        let b = style_menu_button(title);
        b.set_widget_name(&format!("format-row-elements-{id}"));
        context.insert_child_after(&b, Some(&last_transform));
        last_transform = b.clone().upcast();
        let weak = Rc::downgrade(ui);
        b.connect_clicked(move |_| {
            if let Some(ui) = weak.upgrade() {
                tool_actions::activate(&ui, "elements", id);
            }
        });
    }
    // Stable logical groups are leased, rather than duplicated, by individual tools.
    let size_body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    size_body.append(&subject_menu::take(&size_row));
    let size_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    size_slot.set_widget_name("format-row-elements-image-size");
    size_slot.append(&size_body);
    context.insert_child_after(&size_slot, Some(&caption));
    let spacing_body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    context.remove(&spacing_row);

    spacing_body.append(&spacing_row);

    let spacing_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    spacing_slot.set_widget_name("format-row-elements-image-spacing");
    spacing_slot.append(&spacing_body);
    context.insert_child_after(&spacing_slot, Some(&size_slot));
    let transparency_rows = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let tones = [
        (
            pictures::Tone::Brightness,
            "picture-brightness",
            wordcraft_gnome::t!("Brightness (%)"),
            wordcraft_gnome::t!("Image Brightness"),
        ),
        (
            pictures::Tone::Contrast,
            "picture-contrast",
            wordcraft_gnome::t!("Contrast (%)"),
            wordcraft_gnome::t!("Image Contrast"),
        ),
        (
            pictures::Tone::Transparency,
            "picture-transparency",
            wordcraft_gnome::t!("Transparency (%)"),
            wordcraft_gnome::t!("Image Transparency"),
        ),
    ]
    .map(|(tone, id, title, name)| {
        let number = gtk::SpinButton::with_range(tone.least(), 100., 5.);
        number.set_widget_name(id);
        number.set_width_chars(5);
        number.set_valign(gtk::Align::Center);
        accessible_name(&number, name);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let label = gtk::Label::new(Some(title));
        label.set_hexpand(true);
        label.set_xalign(0.);
        row.append(&label);
        row.append(&number);
        transparency_rows.append(&row);
        (tone, number)
    });
    let transparency_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    transparency_slot.set_widget_name("format-row-elements-image-transparency");
    transparency_slot.append(&transparency_rows);
    let border_body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let border_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    border_slot.set_widget_name("format-row-elements-image-border");
    border_slot.append(&border_body);
    let wrap_body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let wrap_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    wrap_slot.set_widget_name("format-row-elements-image-wrap");
    wrap_slot.append(&wrap_body);
    context.insert_child_after(&wrap_slot, Some(&spacing_slot));
    let position_body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let position_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    position_slot.set_widget_name("format-row-elements-image-position");
    position_slot.append(&position_body);
    context.insert_child_after(&position_slot, Some(&wrap_slot));
    context.reorder_child_after(&move_with_text, Some(&position_slot));
    context.insert_child_after(&border_slot, Some(&move_with_text));
    context.insert_child_after(&transparency_slot, Some(&border_slot));
    for (widget, id) in [
        (caption.clone().upcast::<gtk::Widget>(), "image-caption"),
        (decorative.clone().upcast(), "image-decorative"),
        (move_with_text.clone().upcast(), "image-move"),
        (original.clone().upcast(), "image-original"),
        (replace.clone().upcast(), "image-replace"),
        (delete.clone().upcast(), "image-delete"),
    ] {
        let prev = widget.prev_sibling();
        let owner = widget.parent().unwrap().downcast::<gtk::Box>().unwrap();
        owner.remove(&widget);
        let slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
        slot.set_widget_name(&format!("format-row-elements-{id}"));
        slot.append(&widget);
        owner.insert_child_after(&slot, prev.as_ref());
    }
    // Only the menu's own rows are visible. The rest stays for the tools of the toolbar.
    let row = |id: &str| {
        subject_menu::take(&find_widget(&context, &format!("format-row-elements-{id}")).unwrap())
    };
    let page = subject_menu::page;
    // Same order as pictures::WRAPS.
    let wrap_choice = gtk::DropDown::from_strings(&[
        wordcraft_gnome::t!("In Line with Text"),
        wordcraft_gnome::t!("Text Around the Image"),
        wordcraft_gnome::t!("Text Above and Below"),
        wordcraft_gnome::t!("Behind the Text"),
        wordcraft_gnome::t!("In Front of the Text"),
    ]);
    wrap_choice.set_widget_name("picture-wrap");
    accessible_name(&wrap_choice, wordcraft_gnome::t!("Text Wrapping"));
    let wrap_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = gtk::Label::new(Some(wordcraft_gnome::t!("Text Wrapping")));
    title.set_xalign(0.);
    title.set_hexpand(true);
    wrap_row.append(&title);
    wrap_row.append(&wrap_choice);
    let subjects = vec![
        (
            wordcraft_gnome::t!("Size"),
            "size",
            page(&[
                row("image-size"),
                row("image-crop"),
                row("image-rotate-right"),
                row("image-flip-horizontal"),
                row("image-original"),
            ]),
        ),
        (
            wordcraft_gnome::t!("Position"),
            "position",
            page(&[
                wrap_row.upcast(),
                row("image-spacing"),
                subject_menu::switch_row(&move_with_text, "picture-menu-move"),
                drawings::order_row(ui).upcast(),
                drawings::group_button(ui).upcast(),
            ]),
        ),
        (
            wordcraft_gnome::t!("Appearance"),
            "appearance",
            page(&[row("image-transparency")]),
        ),
        (
            wordcraft_gnome::t!("Border"),
            "border",
            page(&[row("image-border")]),
        ),
        (
            wordcraft_gnome::t!("Text"),
            "text",
            page(&[
                subject_menu::switch_row(&caption, "picture-menu-caption"),
                row("image-alt"),
            ]),
        ),
    ];
    subject_menu::hide_rest(&context);
    let subjects = subject_menu::SubjectMenu::install(ui, "image", &pop, &header, subjects);
    context.prepend(&subjects.stack);
    // Keep the header fixed when the window is short.
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_max_content_height(440);
    scroll.set_propagate_natural_height(true);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.remove(&insert);
    root.remove(&context);
    body.append(&context);
    scroll.set_child(Some(&body));
    root.append(&scroll);
    root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    root.append(&insert);
    pop.set_child(Some(&root));
    menu.set_popover(Some(&pop));
    let state = Rc::new(PicturePopover {
        ui: Rc::downgrade(ui),
        pop: pop.clone(),
        context,
        insert: insert.clone(),
        width,
        height,
        spacing,
        tones,
        border: std::cell::OnceCell::new(),
        placement: std::cell::OnceCell::new(),
        move_with_text,
        caption,
        syncing: Cell::new(false),
        target: RefCell::new(None),
    });
    {
        let weak = Rc::downgrade(&state);
        decorative.connect_toggled(move |check| {
            let Some(p) = weak.upgrade().filter(|p| !p.syncing.get()) else {
                return;
            };
            let value = check.is_active();
            p.execute(move |s| {
                s.run("object.altText", &serde_json::json!({"decorative":value}))
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            });
        });
    }
    {
        let weak = Rc::downgrade(&state);
        state.caption.connect_toggled(move |button| {
            let Some(p) = weak.upgrade().filter(|p| !p.syncing.get()) else {
                return;
            };
            let show = button.is_active();
            p.execute(move |s| wordcraft_gnome::captions::set_visible(s, show));
        });
    }
    {
        let weak = Rc::downgrade(&state);
        state.move_with_text.connect_toggled(move |button| {
            let Some(p) = weak.upgrade() else { return };
            if p.syncing.get() {
                return;
            }
            let active = button.is_active();
            p.execute(move |s| {
                s.run("arrange.moveWithText", &serde_json::json!({"value":active}))
                    .map_err(|e| e.to_string())?;
                Ok(())
            });
        });
    }
    for (is_width, n) in [(true, &state.width), (false, &state.height)] {
        let weak = Rc::downgrade(&state);
        n.connect_value_changed(move |n| {
            let Some(s) = weak.upgrade() else {
                return;
            };
            if s.syncing.get() {
                return;
            }
            if let Some((_, w, h)) = s.target.borrow().as_ref() {
                s.syncing.set(true);
                if is_width {
                    s.height.set_value(n.value() * *h as f64 / *w as f64);
                } else {
                    s.width.set_value(n.value() * *w as f64 / *h as f64);
                }
                s.syncing.set(false);
            }
        });
    }
    for (is_width, n) in [(true, &state.width), (false, &state.height)] {
        let weak = Rc::downgrade(&state);
        bind_numeric(ui, n, move |value| {
            let p = weak.upgrade().ok_or("Document closed")?;
            if p.syncing.get() {
                return Ok(());
            }
            p.number_edit(move |session| {
                let mut args = serde_json::json!({"lockAspect":true});
                args[if is_width { "width" } else { "height" }] =
                    serde_json::json!(value * units::points());
                session
                    .run("picture.size", &args)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            })
        });
    }
    {
        let weak = Rc::downgrade(&state);
        bind_numeric(ui, &state.spacing, move |value| {
            let p = weak.upgrade().ok_or("Document closed")?;
            p.number_edit(move |session| {
                pictures::arrange(
                    session,
                    &serde_json::json!({"distance":value * units::points()}),
                )
            })
        });
    }
    install_placement(&state, wrap_choice, &wrap_body, &position_body);
    install_border(ui, &state, &border_body);
    for (tone, number) in &state.tones {
        let (weak, tone) = (Rc::downgrade(&state), *tone);
        bind_numeric(ui, number, move |value| {
            let p = weak.upgrade().ok_or("Document closed")?;
            p.number_edit(move |session| pictures::set_tone(session, tone, value))
        });
    }
    {
        let weak = Rc::downgrade(&state);
        original.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.execute(pictures::original);
            }
        });
    }
    {
        let weak = Rc::downgrade(&state);
        delete.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.execute(pictures::delete);
            }
        });
    }
    for (b, replacing) in [(insert, false), (replace, true)] {
        let weak = Rc::downgrade(ui);
        let parent = parent.downgrade();
        b.connect_clicked(move |_| {
            if let (Some(ui), Some(parent)) = (weak.upgrade(), parent.upgrade()) {
                choose_picture(&ui, &parent, replacing);
            }
        });
    }
    {
        let weak = Rc::downgrade(&state);
        pop.connect_show(move |_| {
            if let Some(s) = weak.upgrade() {
                s.refresh();
            }
        });
    }
    state.refresh();
    (menu, state)
}
