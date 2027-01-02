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
#[derive(Clone)]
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

/// Open a document and lay out its pages, so that the window that shows it finds them done.
pub fn open_laid_out(path: &Path) -> Result<Session, String> {
    let mut session = open_document(path)?;
    proofing::configure(&mut session);
    proofing::read_dictionary(&session);
    session.layout();
    Ok(session)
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
    // Pictures come in buffers up to twice their size.
    for bytes in session.doc.media.values_mut() {
        if let Some(bytes) = std::sync::Arc::get_mut(bytes) {
            bytes.shrink_to_fit();
        }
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

/// What a page raster on screen shows, kept to draw only what an edit changes.
pub struct ShownPage {
    draws: wordcraft_render::PageDraws,
    scale: f32,
    dark: bool,
    /// The rows drawn last over the raster and the first of them, as long as the page has them.
    rows: Option<(u32, PageImage)>,
}

impl ShownPage {
    /// Let go of the document's decoded pictures that none of the `shown` pages draws.
    pub fn keep_only_pictures_of<'a>(
        doc: &wordcraft_doc::Document,
        shown: impl Iterator<Item = &'a ShownPage>,
    ) {
        wordcraft_render::PageDraws::keep_only_pictures_of(doc, shown.map(|page| &page.draws));
    }
}

/// How the raster of a [`ShownPage`] becomes the page as it is now.
pub enum PageUpdate {
    Same,
    /// These rows of pixels, the first at the given one, over the raster.
    Rows(u32, PageImage),
    Whole(PageImage),
}

/// The page for the screen, as [`render_page_screen`] draws it: only the rows that differ from
/// `shown`, when a raster of that is still at hand.
pub fn update_page_screen(
    session: &mut Session,
    page_index: usize,
    scale: f32,
    dark: bool,
    shown: Option<&ShownPage>,
) -> Result<(ShownPage, PageUpdate), String> {
    use wordcraft_render::{PageChange, PageDraws, pixel_part, render_part};
    let options = screen_options(session, dark);
    let layout = session.layout();
    let page = layout
        .pages
        .get(page_index)
        .ok_or(wordcraft_gnome::t!("The requested page does not exist"))?;
    let mut next = ShownPage {
        draws: PageDraws::of(&session.doc, page, &options),
        scale,
        dark,
        rows: None,
    };
    let change = shown
        .filter(|old| old.scale == scale && old.dark == dark && scale >= MIN_PAGE_SCALE)
        .map_or(PageChange::All, |old| next.draws.changed_since(&old.draws));
    match change {
        PageChange::None => {
            next.rows = shown.and_then(|old| old.rows.clone());
            return Ok((next, PageUpdate::Same));
        }
        PageChange::Part(part) => {
            let (columns, mut rows) = pixel_part(page, scale, &part);
            // Drawing by software, Mesa compiles another shader for textures whose height is a
            // power of two. One such line among others would hold up a key for 0.2 s.
            if (rows.end - rows.start).is_power_of_two() {
                rows.end += 8;
            }
            // The line drawn for the key before this one only needs what changes in it.
            let known = shown
                .and_then(|old| old.rows.as_ref())
                .filter(|(first, image)| {
                    *first <= rows.start
                        && rows.end <= first + image.height
                        && image.height <= 2 * (rows.end - rows.start)
                });
            if let Some((first, image)) = known {
                let rows = *first..first + image.height;
                let part = (columns.clone(), rows);
                if let Some(output) =
                    render_part(&session.doc, page, &next.draws, scale, part, &options)
                    && let Some(image) = with_columns(image, columns.start, &output)
                {
                    next.rows = Some((*first, image.clone()));
                    return Ok((next, PageUpdate::Rows(*first, image)));
                }
            }
            // Past half the page, a whole raster costs about the same and leaves nothing over it.
            let few = f64::from(rows.end - rows.start) < f64::from(page.h * scale) / 2.0;
            let first = rows.start;
            if few
                && let Some(output) = render_part(
                    &session.doc,
                    page,
                    &next.draws,
                    scale,
                    (0..u32::MAX, rows),
                    &options,
                )
            {
                let image = PageImage {
                    width: output.width,
                    height: output.height,
                    rgba: output.pixels,
                    total_pages: layout.pages.len(),
                };
                next.rows = Some((first, image.clone()));
                return Ok((next, PageUpdate::Rows(first, image)));
            }
        }
        PageChange::All => {}
    }
    let image = render_page_screen(session, page_index, scale, dark)?;
    Ok((next, PageUpdate::Whole(image)))
}

/// `image` with `part`, of the same height, over its columns from `first` on.
fn with_columns(
    image: &PageImage,
    first: u32,
    part: &wordcraft_render::Rendered,
) -> Option<PageImage> {
    let (stride, piece) = (image.width as usize * 4, part.width as usize * 4);
    let columns = first as usize * 4..first as usize * 4 + piece;
    if part.height != image.height || columns.end > stride || piece == 0 {
        return None;
    }
    let mut image = image.clone();
    for (row, new) in image
        .rgba
        .chunks_exact_mut(stride)
        .zip(part.pixels.chunks_exact(piece))
    {
        row.get_mut(columns.clone())?.copy_from_slice(new);
    }
    Some(image)
}

/// Pages are never drawn smaller than this.
const MIN_PAGE_SCALE: f32 = 0.15;

fn screen_options(session: &Session, dark: bool) -> wordcraft_render::RenderOptions {
    let mut options = wordcraft_render::RenderOptions::default();
    options.display.marks = session.view.marks;
    options.display.markup = session.view.show_markup;
    options.dark = dark;
    options
}

fn render_page_pixels(
    session: &mut Session,
    page_index: usize,
    scale: f32,
    premultiplied: bool,
    dark: bool,
) -> Result<PageImage, String> {
    let scale = if scale.is_finite() {
        scale.max(MIN_PAGE_SCALE)
    } else {
        1.0
    };
    let options = screen_options(session, dark);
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

pub mod graphics;
pub mod memory;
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

pub mod recent_previews;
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
