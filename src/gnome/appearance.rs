use super::*;

thread_local! {static CSS_INSTALLED:Cell<bool>=const{Cell::new(false)};}
// Asked on every frame, so the file of preferences is read only once.
thread_local! {static WHITE_PAGES:Cell<Option<bool>>=const{Cell::new(None)};}
fn white_pages() -> bool {
    WHITE_PAGES.get().unwrap_or_else(|| {
        let on = wordcraft_gnome::preferences::white_pages();
        WHITE_PAGES.set(Some(on));
        on
    })
}
/// Whether the pages are dark, which the window can be without them.
pub(super) fn dark_pages() -> bool {
    adw::StyleManager::default().is_dark() && !white_pages()
}
/// The color of a faint mark over the page.
pub(super) fn page_mark_color(widget: &impl IsA<gtk::Widget>) -> gdk::RGBA {
    if white_pages() {
        gdk::RGBA::BLACK
    } else {
        widget.as_ref().color()
    }
}
/// The switch in Preferences.
pub(super) fn white_pages_row(dialog: &adw::PreferencesDialog) -> adw::SwitchRow {
    let row = adw::SwitchRow::new();
    row.set_title(wordcraft_gnome::t!("White Pages in Dark Style"));
    row.set_subtitle(wordcraft_gnome::t!(
        "Documents keep their own colors while the rest of Leaf is dark"
    ));
    row.set_widget_name("preferences-white-pages");
    row.set_active(white_pages());
    let weak = dialog.downgrade();
    row.connect_active_notify(move |row| {
        if let Err(e) = wordcraft_gnome::preferences::set_white_pages(row.is_active())
            && let Some(dialog) = weak.upgrade()
        {
            dialog.add_toast(toast(&wordcraft_gnome::i18n::interpolate(
                wordcraft_gnome::t!("Could Not Save Preferences: {e}"),
                &[("e", e)],
            )));
        }
        WHITE_PAGES.set(Some(row.is_active()));
        if adw::StyleManager::default().is_dark() {
            WORKSPACES.with(|hosts| {
                for host in hosts.borrow().iter() {
                    for (_, ui) in host.docs.borrow().iter() {
                        refresh_document_appearance(ui);
                    }
                }
            });
        }
    });
    row
}
pub(super) fn apply_theme(mode: u32) {
    adw::StyleManager::default().set_color_scheme(match mode {
        1 => adw::ColorScheme::ForceLight,
        2 => adw::ColorScheme::ForceDark,
        _ => adw::ColorScheme::Default,
    });
}
// GNOME Text Editor's grouped-checkbutton theme selector; see data/THEME_SELECTOR_SOURCES.md.
pub(super) fn theme_selector() -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.set_widget_name("theme-selector");
    row.add_css_class("leaf-theme-selector");
    row.set_hexpand(true);
    let mut buttons: Vec<gtk::CheckButton> = Vec::new();
    for (mode, label) in [
        wordcraft_gnome::t!("Follow System"),
        wordcraft_gnome::t!("Light"),
        wordcraft_gnome::t!("Dark"),
    ]
    .into_iter()
    .enumerate()
    {
        let button = gtk::CheckButton::new();
        button.set_widget_name(&format!("theme-{mode}"));
        button.add_css_class("theme-selector");
        button.add_css_class(["follow", "light", "dark"][mode]);
        button.set_hexpand(true);
        button.set_halign(gtk::Align::Center);
        button.set_focus_on_click(false);
        accessible_name(&button, label);
        button.set_tooltip_text(Some(label));
        if let Some(first) = buttons.first() {
            button.set_group(Some(first));
        }
        button.set_active(wordcraft_gnome::preferences::theme() == mode as u32);
        button.connect_toggled(move |b| {
            if b.is_active() && wordcraft_gnome::preferences::theme() != mode as u32 {
                if wordcraft_gnome::preferences::set_theme(mode as u32).is_ok() {
                    apply_theme(mode as u32);
                }
            }
        });
        row.append(&button);
        buttons.push(button);
    }
    let sync = |row: &gtk::Box| {
        if let Some(button) = find_widget(
            row,
            &format!("theme-{}", wordcraft_gnome::preferences::theme()),
        )
        .and_then(|w| w.downcast::<gtk::CheckButton>().ok())
        {
            button.set_active(true);
        }
    };
    row.connect_map(sync);
    let weak = row.downgrade();
    adw::StyleManager::default().connect_color_scheme_notify(move |_| {
        if let Some(row) = weak.upgrade() {
            sync(&row);
        }
    });
    row
}
pub(super) fn install_css() {
    if CSS_INSTALLED.with(|s| s.replace(true)) {
        return;
    }
    let theme_provider = gtk::CssProvider::new();
    theme_provider.load_from_string(include_str!("../../data/theme-selector.css"));
    let provider = gtk::CssProvider::new();
    // Adwaita suministra color, espaciados y estados; CSS mínimo para papel.
    provider.load_from_string("
      .toolbar-drop-after { box-shadow: inset 0 -2px @accent_color; }
      .outline-drop-before { box-shadow: inset 0 2px @accent_color; }
      .leaf-ruler { background: white; color: #292929; border-radius: 2px; box-shadow: 0 0 0 1px alpha(black, 0.12); }
      .document-scroll { background: @window_bg_color; }
      .document-sheet { background: white; border-radius: 6px; box-shadow: 0 1px 4px alpha(black, 0.15); }
      .leaf-dark-document .document-sheet, .leaf-dark-document .thumbnail-sheet { background: #333333; }
      .start-paper-preview { border-radius: 2px; background: white; box-shadow: 0 1px 2px alpha(black, 0.16); }
      .thumbnail-sheet { background: white; border-radius: 6px; border: 1px solid alpha(black, 0.12); background-clip: content-box; }
      /* Seen over a white page with the dark style too. */
      .start-discard { background: @window_bg_color; color: @window_fg_color; min-width: 28px; min-height: 28px; padding: 0; box-shadow: 0 0 0 1px alpha(black, 0.12); }
      .start-discard:hover { background: mix(@window_bg_color, @window_fg_color, 0.1); }
      .thumbnail-blank { border-radius: 6px; background: alpha(@window_fg_color, 0.06); }
      .thumbnail-button { padding: 8px 12px; min-width: 0; min-height: 0; }
      .thumbnail-button.selected-thumb { background: alpha(@window_fg_color, 0.09); }
      /* A docked panel keeps the space that a popover leaves around its content. */
      scrolledwindow.format-popover > viewport { padding: 6px 12px; }
      .sidebar-selector button { border-radius: 10px; }
      .comment-thread { background: alpha(@window_fg_color, 0.05); border-radius: 8px; }
      .comment-thread.selected { background: alpha(@window_fg_color, 0.09); }
      .comment-thread .comment-body { font-weight: normal; }
      .comment-thread separator.comment-divider { background: alpha(@window_fg_color, 0.16); min-height: 1px; }
      button.mixed { background: alpha(@accent_bg_color, 0.18); }
splitbutton.leaf-format-split > button { border-top-right-radius: 0; border-bottom-right-radius: 0; }
      splitbutton.leaf-format-split > menubutton > button { border-top-left-radius: 0; border-bottom-left-radius: 0; }
      splitbutton.leaf-format-split:dir(rtl) > button { border-radius: 0 6px 6px 0; }
      splitbutton.leaf-format-split:dir(rtl) > menubutton > button { border-radius: 6px 0 0 6px; }
      splitbutton.leaf-format-split.split-active { background: alpha(@window_fg_color, 0.12); border-radius: 6px; }
      .sidebar-choice > button:not(:hover) { background: transparent; box-shadow: none; }
      .sidebar-choice > button:hover { background: alpha(@window_fg_color, 0.08); }
      button.outline-expander { min-width: 18px; min-height: 24px; padding: 0; }
      .search-options > button { background: transparent; box-shadow: none; }
      entry.search-with-options { padding-right: 38px; }
      entry.search-with-options:dir(rtl) { padding-right: 9px; padding-left: 38px; }
      button.search-replace { min-width: 24px; min-height: 24px; padding: 0; }
      .style-popover button, .format-popover button, .plain-rows button, .context-split button { font-weight: normal; }
      .bookmark-name { font-weight: normal; }
      .menu-row { padding-left: 10px; padding-right: 8px; }
      .subject-row { padding-left: 17px; padding-right: 8px; }
      .style-row.current-style, .format-popover button.current-style, .table-borders button.current-style { background: alpha(@window_fg_color, 0.14); border-radius: 6px; }
      .format-popover button:checked:not(.split-action) { background: alpha(@window_fg_color, 0.14); }
      .format-popover .size-field { border: none; border-radius: 6px; }
      .format-popover .size-controls spinbutton { background: transparent; box-shadow: none; border: none; }
      .format-popover .size-controls spinbutton text { background: transparent; }
      .format-popover .size-controls button { background: transparent; box-shadow: none; border: none; }
      .word-counter { border-radius: 99px; padding: 4px 14px; font-weight: normal; }
      .page-indicator, .zoom-value, .word-counter { font-feature-settings: 'tnum'; }
    ");
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &theme_provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
