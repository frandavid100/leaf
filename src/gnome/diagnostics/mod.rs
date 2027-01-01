//! Opt-in diagnostics: GUI regression checks, synthetic fixtures and demo
//! setup driven by command-line flags. None of this runs during normal use;
//! every entry point is reached only through a test flag. Leaf ships these
//! checks so CI can run them against the installed Flatpak it publishes.
//!
//! Most files are named after what they check. The ones below are release
//! regression bundles, named after the alpha or issue sweep that introduced
//! them; each covers several unrelated features, so it keeps its name and
//! this index says what is inside. `register.rs` maps flags to checks.
//!
//! | Module | Covers |
//! | --- | --- |
//! | `alpha28` | Page sections and fit, thumbnails and active page, note actions, reference dialogs, picture move/resize |
//! | `alpha29` | Picture handles and inline/floating moves, automatic references, captions, fields, links, TOC settings, footnotes, equations |
//! | `alpha30` | Caret page, image viewport, font/language repeat, paragraph pairs, disabled elements, Review type filter, TOC navigation |
//! | `alpha31` | Incremental pending formatting, headers |
//! | `alpha42` | Start view controls, search field, sidebar preference, tab breakpoints, document menu, closing with unsaved work |
//! | `alpha43` | Image alt text, crop and decorative flag, picture placement, language search, list templates and start numbers, Redo history, table tool control
//! | `cells265` | Borders on selected cells or the whole table (#265), whole-table cell margins (#268) |
//! | `dictionaries84` | Hunspell dictionary folder chooser, live refresh, persistent access (issue #84) |
//! | `everyday47` | A file opens in one tab, recent documents, window title, word count, word and page break keys |
//! | `recent-home` | Recent documents in Home: pages, passwords and clearing |
//! | `gnome145` | Docked format panels, tools of the selection, sidebar views, notices and deselecting |
//! | `finding48` | Resume, reopen a closed tab, find next, go to page, text files and dropped documents |
//! | `insert48` | Dates, symbols, templates, PDF pages, full screen and the font of new documents |
//! | `writing48` | Headings, dashes, repeating, cleaning, accepting all changes and word lists |
//! | `chooser402` | typing at once in the font and language choosers (issue #402) |
//! | `simple49` | save Markdown and RTF files in place, asking about losses |
//! | `disk392` | automatic saving leaves alone a file that another program changed |
//! | `files48` | rename, duplicate and insert documents, sort and convert tables |
//! | `citations377` | citations with one and several sources, their style, the bibliography and the sources |
//! | `access04` | the accessibility problems in the Review panel, solved one after another |
//! | `lists03` | lists of figures and of tables, inserted and changed from the panel |
//! | `design48` | page background, drop caps, lighter pictures, whole pages and the word counter |
//! | `drawings48` | Text boxes and shapes with the pointer |
//! | `forms53` | Filling in a protected form and lifting its protection |
//! | `losses62` | The notice of what a file has and Leaf does not keep |
//! | `review67` | Reading without the marks of changes, and resolving one alone |
//! | `versions48` | Passwords and the comparison of two versions |
//! | `typing48` | Tab, Page Down, paragraph, case and spacing keys, and correction switches |
//! | `retest48` | What failed in the first test of alpha.48: export, Tab in styled lists, split changes and Shift+F3 |
//! | `fonts279` | Missing-font notice: several families and tabs, failed or cancelled download, no viewer, live refresh (issue #279) |
//! | `format136` | Format menu families, native colours, direct fonts, pointer back navigation (issue #136) |
//! | `issues300` | Shortcuts in non-Latin layouts (#300), toolbar font size (#284), incomplete PDF warning (#293) |
//! | `maintenance45` | Zoom (#278), system font install (#279), picture delete (#280), style catalogue (#259) |
//! | `navigation131` | Sidebar representations, independent scroll, return from Review and Search (issue #131) |
//! | `review29` | Review panel filters, mixed items, apply, revisions, shared elements, table group history |
//! | `sweep18` | Icons, compact mode, reapply, language, theme, navigation; table and text pointer cases |
//! | `sweep19` | Font menu, paragraph drag, links (issue sweep 19 follow-ups) |
//! | `sweep20` | Pointer interactions from issue sweep 20 |
//! | `toolbar41` | Bottom toolbar: direct and overflow controls, preferences, reorder, resize, reopen |
//! | `workflows35` | Search, selection, regex errors, next style, plain paste, format painter, images, outline, fonts, templates, drag and drop, clipboard images |
//! | `workflows36` | Tabs, search, fonts, template folder |
//! | `workflows37` | Gallery, thumbnails, geometry, modal input, first save |
//! | `workflows38` | Start view combinations with recovery records, appearance modes |
//! | `workflows40` | Start folder, bottom bar groups, reversible sidebar |
use super::*;

/// True when Leaf was started with the given command-line flag. Diagnostic
/// checks and demo modes use flags; normal use never passes one. Production
/// code that needs a test hook asks here, so every hook can be found by
/// searching for `diagnostics::flag` and `diagnostics::any_flag`.
pub(super) fn flag(name: &str) -> bool {
    std::env::args().any(|arg| arg == name)
}

/// True when any command-line flag satisfies `test`.
pub(super) fn any_flag(test: impl Fn(&str) -> bool) -> bool {
    std::env::args().any(|arg| test(&arg))
}

/// Open a page inside Preferences as a click on its row does.
fn open_preferences(dialog: &adw::PreferencesDialog, row: &str) {
    let row = find_widget(dialog, row)
        .and_downcast::<adw::ActionRow>()
        .unwrap();
    adw::prelude::ActionRowExt::activate(&row);
}

/// What the window shows. GTK has nothing to give between asking for a frame, as the caret does
/// when it starts to fade, and drawing it.
async fn drawn(window: &ApplicationWindow) -> gtk::gsk::RenderNode {
    for _ in 0..100 {
        let snapshot = gtk::Snapshot::new();
        gtk::WidgetPaintable::new(Some(window)).snapshot(
            &snapshot,
            window.width() as f64,
            window.height() as f64,
        );
        if let Some(node) = snapshot.to_node() {
            return node;
        }
        glib::timeout_future(std::time::Duration::from_millis(10)).await;
    }
    panic!("the window was not drawn");
}

/// The Text menu offers the font size only while it is out of the toolbar.
fn place_font_size(ui: &Rc<Ui>, placement: wordcraft_gnome::toolbar::Placement) {
    let mut order = wordcraft_gnome::preferences::toolbar_placements("text");
    order.iter_mut().find(|(id, _)| id == "size").unwrap().1 = placement;
    wordcraft_gnome::preferences::set_toolbar_placements("text", &order).unwrap();
    ui.quick_tools.borrow().as_ref().unwrap().layout();
}

pub(super) mod startup_commands;

#[path = "dictionaries84.rs"]
pub(super) mod dictionaries84_checks;
pub(super) use dictionaries84_checks::*;
#[path = "pending_issues.rs"]
pub(super) mod pending_issue_checks;
pub(super) use pending_issue_checks::*;
#[path = "clipboard.rs"]
pub(super) mod clipboard_checks;
pub(super) use clipboard_checks::*;
#[path = "captions.rs"]
pub(super) mod caption_checks;
pub(super) use caption_checks::*;
#[path = "alpha31.rs"]
pub(super) mod alpha31_checks;
pub(super) use alpha31_checks::*;
#[path = "format136.rs"]
pub(super) mod format136_checks;
pub(super) use format136_checks::*;
#[path = "accessibility.rs"]
pub(super) mod accessibility_checks;
pub(super) use accessibility_checks::*;
#[path = "adaptive.rs"]
pub(super) mod adaptive_checks;
pub(super) use adaptive_checks::*;
#[path = "annotations.rs"]
pub(super) mod annotation_checks;
pub(super) use annotation_checks::*;
#[path = "canvas.rs"]
pub(super) mod canvas_checks;
pub(super) use canvas_checks::*;
#[path = "columns.rs"]
pub(super) mod columns_checks;
pub(super) use columns_checks::*;
#[path = "context.rs"]
pub(super) mod context_checks;
pub(super) use context_checks::*;
#[path = "navigation131.rs"]
pub(super) mod navigation131_checks;
pub(super) use navigation131_checks::*;
#[path = "alpha30.rs"]
pub(super) mod alpha30_checks;
pub(super) use alpha30_checks::*;
#[path = "review29.rs"]
pub(super) mod review29_checks;
pub(super) use review29_checks::*;
#[path = "alpha29.rs"]
pub(super) mod alpha29_checks;
pub(super) use alpha29_checks::*;
#[path = "alpha28.rs"]
pub(super) mod alpha28_checks;
pub(super) use alpha28_checks::*;
#[path = "register.rs"]
pub(super) mod diagnostic_registration;
pub(super) use diagnostic_registration::*;
#[path = "sweep18.rs"]
pub(super) mod diagnostic_sweep18;
pub(super) use diagnostic_sweep18::*;
#[path = "sweep19.rs"]
pub(super) mod diagnostic_sweep19;
pub(super) use diagnostic_sweep19::*;
#[path = "sweep20.rs"]
pub(super) mod diagnostic_sweep20;
pub(super) use diagnostic_sweep20::*;
#[path = "document_tools.rs"]
pub(super) mod document_tools_checks;
pub(super) use document_tools_checks::*;
#[path = "header_options.rs"]
pub(super) mod header_options_checks;
pub(super) use header_options_checks::*;
#[path = "headers.rs"]
pub(super) mod headers_checks;
pub(super) use headers_checks::*;
#[path = "interactions.rs"]
pub(super) mod interaction_checks;
pub(super) use interaction_checks::*;
#[path = "issues.rs"]
pub(super) mod issue_checks;
pub(super) use issue_checks::*;
#[path = "lifecycle.rs"]
pub(super) mod lifecycle_checks;
pub(super) use lifecycle_checks::*;
#[path = "localization.rs"]
pub(super) mod localization_checks;
pub(super) use localization_checks::*;
#[path = "motion.rs"]
pub(super) mod motion_checks;
pub(super) use motion_checks::*;
#[path = "navigation.rs"]
pub(super) mod navigation_checks;
pub(super) use navigation_checks::*;
#[path = "paintable.rs"]
pub(super) mod paintable_checks;
pub(super) use paintable_checks::*;
#[path = "paragraph.rs"]
pub(super) mod paragraph_checks;
pub(super) use paragraph_checks::*;
#[path = "performance.rs"]
pub(super) mod performance_checks;
pub(super) use performance_checks::*;
#[path = "performance_checks.rs"]
pub(super) mod performance_checks_checks;
pub(super) use performance_checks_checks::*;
#[path = "popovers.rs"]
pub(super) mod popovers_checks;
pub(super) use popovers_checks::*;
#[path = "printing.rs"]
pub(super) mod printing_checks;
pub(super) use printing_checks::*;
#[path = "search.rs"]
pub(super) mod search_checks;
pub(super) use search_checks::*;
#[path = "spellcheck.rs"]
pub(super) mod spellcheck_checks;
pub(super) use spellcheck_checks::*;
#[path = "startup.rs"]
pub(super) mod startup_demos;
pub(super) use startup_demos::*;
#[path = "styles.rs"]
pub(super) mod styles_checks;
pub(super) use styles_checks::*;
#[path = "view_tests.rs"]
pub(super) mod view_tests_checks;
pub(super) use view_tests_checks::*;
#[path = "dialogs.rs"]
pub(super) mod dialog_checks;
#[path = "workflows35.rs"]
pub(super) mod workflows35_checks;
#[path = "workflows36.rs"]
pub(super) mod workflows36_checks;
pub(super) use dialog_checks::*;
#[path = "access04.rs"]
pub(super) mod access04_checks;
#[path = "alpha42.rs"]
pub(super) mod alpha42_checks;
#[path = "alpha43.rs"]
pub(super) mod alpha43_checks;
#[path = "capture_ready.rs"]
pub(super) mod capture_ready;
#[path = "cells265.rs"]
pub(super) mod cells265_checks;
#[path = "chooser402.rs"]
pub(super) mod chooser402_checks;
#[path = "citations377.rs"]
pub(super) mod citations377_checks;
#[path = "design48.rs"]
pub(super) mod design48_checks;
#[path = "disk392.rs"]
pub(super) mod disk392_checks;
#[path = "drawings48.rs"]
pub(super) mod drawings48_checks;
#[path = "everyday47.rs"]
pub(super) mod everyday47_checks;
#[path = "files48.rs"]
pub(super) mod files48_checks;
#[path = "finding48.rs"]
pub(super) mod finding48_checks;
#[path = "fonts279.rs"]
pub(super) mod fonts279_checks;
#[path = "forms53.rs"]
pub(super) mod forms53_checks;
#[path = "gnome145.rs"]
pub(super) mod gnome145_checks;
#[path = "insert48.rs"]
pub(super) mod insert48_checks;
#[path = "issues300.rs"]
pub(super) mod issues300_checks;
#[path = "lists03.rs"]
pub(super) mod lists03_checks;
#[path = "losses62.rs"]
pub(super) mod losses62_checks;
#[path = "maintenance45.rs"]
pub(super) mod maintenance45_checks;
#[path = "recent_home.rs"]
pub(super) mod recent_home_checks;
#[path = "retest48.rs"]
pub(super) mod retest48_checks;
#[path = "review67.rs"]
pub(super) mod review67_checks;
#[path = "simple49.rs"]
pub(super) mod simple49_checks;
#[path = "toolbar41.rs"]
pub(super) mod toolbar41_checks;
#[path = "typing48.rs"]
pub(super) mod typing48_checks;
#[path = "versions48.rs"]
pub(super) mod versions48_checks;
#[path = "windows.rs"]
pub(super) mod windows_checks;
#[path = "workflows37.rs"]
pub(super) mod workflows37_checks;
#[path = "workflows38.rs"]
pub(super) mod workflows38_checks;
#[path = "workflows40.rs"]
pub(super) mod workflows40_checks;
#[path = "writing48.rs"]
pub(super) mod writing48_checks;
