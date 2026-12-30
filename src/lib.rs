//! GTK-independent adapters between WordCraft and Leaf's GNOME interface.
//! Opening, pagination and rendering logic here does not depend on GTK.

extern crate self as wordcraft_gnome;
pub mod autocorrect;
pub mod captions;
pub mod cell_borders;
pub mod cell_margins;
pub mod cleaning;
pub mod clipboard_html;
pub mod comparison;
pub mod font_install;
pub mod forms;
pub mod highlight;
pub mod i18n;

use std::path::Path;
use wordcraft_doc::Document;
use wordcraft_engine::Session;

/// A rendered page as RGBA pixels.
pub struct PageImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub total_pages: usize,
}

/// Documento de demostración de WordCraft: incluye texto, títulos y tabla.
pub fn sample_session() -> Session {
    Session::new(wordcraft_engine::sample::sample_document())
}

/// Utiliza el comando file.open, el mismo que emplea WordCraft.
/// Files of other formats are opened as new documents: writing over them would lose what
/// the format cannot keep. Markdown and RTF are not among them: see [`simple_formats`].
pub fn is_imported(path: &Path) -> bool {
    IMPORTED.iter().any(|kind| has_extension(path, kind))
}
const IMPORTED: [&str; 4] = ["doc", "txt", "html", "htm"];
/// The extensions of the files that Leaf opens.
pub const OPENED: [&str; 9] = [
    "docx", "odt", "doc", "txt", "rtf", "md", "markdown", "html", "htm",
];

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
}

/// Whether Leaf opens files with this extension.
pub fn can_open(path: &Path) -> bool {
    OPENED.iter().any(|kind| has_extension(path, kind))
}

pub fn open_document(path: &Path) -> Result<Session, String> {
    open_protected(path, None)
}

/// Open a file that may have a password. Without the right one the error satisfies
/// `wordcraft_engine::io::needs_password` or `wrong_password`.
pub fn open_protected(path: &Path, password: Option<&str>) -> Result<Session, String> {
    if !path.is_file() {
        return Err(wordcraft_gnome::t!("The file does not exist or is not a regular file").into());
    }
    if !can_open(path) {
        return Err(wordcraft_gnome::t!(
            "Only DOCX, DOC, ODT, TXT, RTF, Markdown and HTML files are supported"
        )
        .into());
    }
    let name = path.to_str().ok_or(wordcraft_gnome::t!(
        "The file name has characters that Leaf cannot use. Rename the file and try again."
    ))?;
    let mut session = Session::new(Document::new());
    session
        .run(
            "file.open",
            &serde_json::json!({"path": name, "password": password}),
        )
        .map_err(|e| {
            wordcraft_gnome::i18n::interpolate(
                wordcraft_gnome::t!(
                    "The file is damaged or has content that Leaf cannot read. Details: {e}"
                ),
                &[("e", format!("{}", e))],
            )
        })?;
    if is_imported(path) {
        // Saving asks for a document file: nothing writes over the original.
        session.path = None;
    }
    Ok(session)
}

/// Rasterización fiel de una página, con el propio maquetador de WordCraft.
/// Pixel allocation is bounded below; display density is independent of document zoom.
pub fn render_page(
    session: &mut Session,
    page_index: usize,
    scale: f32,
) -> Result<PageImage, String> {
    render_page_pixels(session, page_index, scale, false, false)
}

/// Native GTK texture data. Retains the renderer's premultiplied RGBA buffer
/// instead of copying and unpremultiplying every pixel on the UI thread.
pub fn render_page_premultiplied(
    session: &mut Session,
    page_index: usize,
    scale: f32,
) -> Result<PageImage, String> {
    render_page_pixels(session, page_index, scale, true, false)
}

/// Screen-only appearance; document data, printing and export are unchanged.
pub fn render_page_screen(
    session: &mut Session,
    page_index: usize,
    scale: f32,
    dark: bool,
) -> Result<PageImage, String> {
    render_page_pixels(session, page_index, scale, true, dark)
}

fn render_page_pixels(
    session: &mut Session,
    page_index: usize,
    scale: f32,
    premultiplied: bool,
    dark: bool,
) -> Result<PageImage, String> {
    let scale = if scale.is_finite() {
        scale.max(0.15)
    } else {
        1.0
    };
    let mut options = wordcraft_render::RenderOptions::default();
    options.display.marks = session.view.marks;
    options.display.markup = session.view.show_markup;
    options.dark = dark;
    let layout = session.layout();
    let count = layout.pages.len();
    let page = layout
        .pages
        .get(page_index)
        .ok_or(wordcraft_gnome::t!("The requested page does not exist"))?;
    // Es una prueba funcional, no un visor para archivos gigantes.
    let width = (page.w * scale).ceil();
    let height = (page.h * scale).ceil();
    if !width.is_finite() || !height.is_finite() || width * height > 12_000_000.0 {
        return Err(wordcraft_gnome::t!("The page exceeds the preview size limit").into());
    }
    let output = wordcraft_render::render_page(&session.doc, page, scale, &options);
    let rgba = if premultiplied {
        output.pixels
    } else {
        output.to_straight()
    };
    if output.width == 0
        || output.height == 0
        || rgba.len() != output.width as usize * output.height as usize * 4
    {
        return Err(wordcraft_gnome::t!("The page could not be drawn").into());
    }
    Ok(PageImage {
        width: output.width,
        height: output.height,
        rgba,
        total_pages: count,
    })
}

pub mod viewer_layout;

pub mod selection;

pub mod dates;
pub mod editing;

pub mod formatting;

pub mod save_name;
pub mod saving;

pub mod preferences;

pub mod table_data;
pub mod tables;

pub mod statistics;
pub mod styles;

pub mod caret_motion;

pub mod search;

pub mod navigation;

pub mod dictionaries;
pub mod document_properties;
pub mod drawings;
pub mod header_footer;
pub mod page_background;
pub mod page_options;
pub mod pdf_export;
pub mod pictures;
pub mod places;
pub mod proofing;
pub mod proofing_defaults;

pub mod accessible_text;
pub mod annotations;
pub mod links;
pub mod printing;
pub mod private_folder;
pub mod text_properties;

pub mod mac_keys;
pub mod selection_ink;
pub mod shortcut_keys;

pub mod history;

pub mod ruler;

pub mod equations;
pub mod references;
pub mod regional_defaults;

pub mod review;

pub mod operations;

pub mod recovery;
pub mod templates;

pub mod document_fonts;

pub mod format_painter;

mod search_lines;

pub mod toolbar;

pub mod paragraph_borders;
pub mod shading_padding;
pub mod simple_formats;

pub mod list_design;
pub mod list_levels;
pub mod losses;
