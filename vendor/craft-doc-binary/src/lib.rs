//! Reader and writer for the Word 97-2003 binary file format (`.doc`, [MS-DOC]), WordCraft's.
//!
//! [`read`] turns the bytes of a `.doc` file into a [`craft_wordmodel::Document`], and [`write()`]
//! turns a document into a Word 97-2003 `.doc` file (the `write` module lists what it keeps).
//! Both follow the public specification ([MS-DOC], Word (.doc) Binary File Format, Microsoft Open
//! Specifications). The reader, like the other Craft parsers, is lenient by design (unknown
//! structures are skipped, bad numbers fall back to defaults) and bounded (stream sizes, piece
//! counts and property counts are capped), so hostile input yields an error or a best-effort
//! document, never a panic.
//!
//! Word 6.0/95 files, which that specification does not cover, are read by `word6` from their
//! observed layout: their text, formatting and tables so far.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
// The code came from an app whose lints allow this.
#![allow(clippy::type_complexity)]

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;

pub mod art;
mod crypt;
mod dop;
mod drawing;
mod fib;
mod fkp;
mod fmt;
mod form;
pub mod lang;
mod list;
mod media;
mod metadata;
mod notes;
mod officeart;
mod ole;
mod piece;
mod rmark;
mod sections;
mod sprm;
mod stsh;
mod style_ids;
mod table;
mod unread;
mod word6;
mod write;

pub use ole::Embedder;
pub use style_ids::named as style_names;
pub use unread::Unread;
pub use write::write;

use std::sync::Arc;

use craft_wordmodel::link::{hyperlink_field, hyperlink_target, macro_button_text};
use craft_wordmodel::para::InlineObject;
use craft_wordmodel::para::NoteKind;
use craft_wordmodel::para::Paragraph;
use craft_wordmodel::para::Run;
use craft_wordmodel::props::CharProps;
use craft_wordmodel::section::HeaderSet;
use craft_wordmodel::styles::{StyleKind, StyleSheet};
use craft_wordmodel::{Document, PartKind};

use fkp::Bins;
use piece::{PieceTable, PrmRef};
use sprm::Prl;
use table::ParaOut;

/// Largest stream we materialise (bytes); the engine already caps whole files at 2 GB.
const MAX_STREAM: u64 = 1 << 30;
/// Most header/footer parts we create (matches the docx reader's cap).
const MAX_PARTS: usize = 50_000;
/// Default for [`Limits::max_chars`]: the most characters materialised across every story walk
/// of one document (body, headers, notes, text boxes) by [`read`]. The working budget is also
/// tied to the WordDocument stream (see [`Limits`]); this caps even a maximal stream. A caller
/// of [`read_with_limits`] may set a higher value.
const MAX_TOTAL_CHARS: u64 = 64 << 20;
/// Default for [`Limits::max_paragraphs`]: the most paragraph and cell marks across every story
/// walk of one document that [`read`] allows (a caller of [`read_with_limits`] may set a higher
/// value, and then the figures below grow with it). The character
/// budget does not see them: a mark is one byte of the file but about 1 KB of document, so a
/// file of nothing but marks would grow memory about a thousand times faster than its size.
/// The cap bounds a flood to about 2 GB while reading (about 4 GB at the very cap, when the
/// blocks are assembled). Past it the read fails with [`DocbinError::Limit`]. Real documents stay far below it:
/// 50 paragraphs on each of 10,000 pages is 500,000, and a 10,000-page one-column table (46
/// rows, each a cell mark plus a row mark) is about 920,000.
const MAX_PARAGRAPHS: usize = 2_000_000;
/// Bytes of repeated work per document beyond the text itself: piece Prm grpprls (Prcs, up
/// to 64 KB each) interpreted (#3692), hyperlink targets (#3708), picture alt text (#3709)
/// and floating objects (#3710) copied into every run or anchor, bookmarks copied into
/// every walk of their story (#1818; a header is walked once per section), and the paragraph
/// properties each mark reads from the Data stream (`sprmPHugePapx`, up to 64 KB a mark). Past
/// it Prms are skipped, copied strings left empty, floating objects and bookmarks dropped and a
/// mark keeps its own PAPX, each kind logged once a document ([`Work::log`]).
const MAX_WORK: u64 = 64 << 20;

/// What the [`MAX_WORK`] budget pays for, and leaves out once it is spent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cost {
    /// A piece's Prm grpprl: past the budget the piece keeps its CHPX formatting only.
    Formatting,
    /// A hyperlink target copied into a run of its result: past it the text is kept, unlinked.
    LinkTarget,
    /// A picture's alt text copied into an anchor: past it the picture has none.
    AltText,
    /// A floating object copied into its anchor: past it the object is left out.
    FloatingObject,
    /// A bookmark's start and end copied into a story walk: past it the bookmark is left out
    /// and its text kept.
    Bookmark,
    /// A paragraph's properties read from the Data stream (`sprmPHugePapx`), once per mark: past
    /// it a mark keeps the properties its own PAPX holds.
    ParagraphProps,
    /// A form field's definition: past it the field keeps only its text.
    FormField,
}

impl Cost {
    const ALL: [Cost; 7] =
        [Cost::Formatting, Cost::LinkTarget, Cost::AltText, Cost::FloatingObject, Cost::Bookmark, Cost::ParagraphProps, Cost::FormField];

    /// What is left out, for the log.
    fn left_out(self) -> &'static str {
        match self {
            Cost::Formatting => "some text keeps only part of its formatting",
            Cost::LinkTarget => "some hyperlinks' text is kept without its link",
            Cost::AltText => "some pictures are left without their alt text",
            Cost::FloatingObject => "some floating shapes and pictures are left out",
            Cost::Bookmark => "some bookmarks are left out",
            Cost::ParagraphProps => "some paragraphs and table rows keep only the properties their own PAPX holds",
            Cost::FormField => "some form fields keep only their text",
        }
    }
}

/// One document's [`MAX_WORK`] budget, and what it has left out (each kind logged once when
/// the document has been read, [`Work::log`]).
struct Work {
    left: std::cell::Cell<u64>,
    dropped: std::cell::Cell<[bool; Cost::ALL.len()]>,
    /// The fields met whose contents aren't read.
    fields: std::cell::Cell<Unread>,
}

impl Work {
    fn new(budget: u64) -> Self {
        Work { left: std::cell::Cell::new(budget), dropped: std::cell::Cell::new([false; Cost::ALL.len()]), fields: Default::default() }
    }

    /// Spends `cost` bytes on `what`: false (and `what` noted as left out) when they aren't left.
    fn charge(&self, cost: u64, what: Cost) -> bool {
        match self.left.get().checked_sub(cost) {
            Some(left) => {
                self.left.set(left);
                true
            }
            None => {
                let mut dropped = self.dropped.get();
                if let Some(d) = Cost::ALL.iter().position(|c| *c == what).and_then(|i| dropped.get_mut(i)) {
                    *d = true;
                }
                self.dropped.set(dropped);
                false
            }
        }
    }

    fn field(&self, instr: &str) {
        let mut fields = self.fields.get();
        fields.field(instr);
        self.fields.set(fields);
    }

    /// The kinds of work left out so far, in [`Cost::ALL`] order.
    fn dropped(&self) -> Vec<Cost> {
        Cost::ALL.iter().zip(self.dropped.get()).filter(|(_, d)| *d).map(|(c, _)| *c).collect()
    }

    /// Logs one warning for each kind left out.
    fn log(&self) {
        let dropped = self.dropped();
        for c in &dropped {
            log::warn!(".doc: the document repeats more than WordCraft copies ({MAX_WORK} bytes): {}", c.left_out());
        }
        #[cfg(test)]
        LAST_DROPPED.with(|d| *d.borrow_mut() = dropped);
    }
}

#[cfg(test)]
thread_local! {
    /// What the last document read on this thread left out for the work budget ([`Work::log`]).
    static LAST_DROPPED: std::cell::RefCell<Vec<Cost>> = const { std::cell::RefCell::new(Vec::new()) };
}
/// `sprmCPicLocation`: the fc of a picture in the Data stream.
const C_PIC_LOCATION: u16 = 0x6A03;
/// `sprmCFSpec`, and what makes a special character 0x01 something else than a picture: the data of
/// a form field (`sprmCFData`) or an object (`sprmCFOle2`, `sprmCFObj`).
const C_SPEC: u16 = 0x0855;
const C_DATA: u16 = 0x0806;
const C_OLE2: u16 = 0x080A;
const C_OBJ: u16 = 0x0856;
/// `sprmCSymbol`: the record font and character of a symbol character ([MS-DOC] §2.6.1); the
/// text stream holds the placeholder U+0028 at its position.
const C_SYMBOL: u16 = 0x6A09;
/// `sprmPIlvl` / `sprmPIlfo`: the paragraph's list level and list.
use fmt::{P_ILFO, P_ILVL};
/// `sprmPHugePapx`: the whole PAPX of a paragraph that is too large for its FKP page (a table row with
/// many cells) is this one sprm, whose operand is the offset of the real properties in the Data stream.
const P_HUGE_PAPX: u16 = 0x6646;
/// `sprmPTableProps`: like `sprmPHugePapx`, the offset of a `PrcData` in the Data stream. The two
/// may refer to records that begin with each other, and the chain ends in one that begins with
/// neither ([MS-DOC] §2.6.2).
const P_TABLE_PROPS: u16 = 0x646B;
/// `sprmPIstd`: the paragraph style. The FKP's own istd is zero when its PAPX is a `sprmPHugePapx`,
/// so the style is the expanded properties' one.
const P_ISTD: u16 = 0x4600;
/// Most references followed from one PAPX. A chain longer than this, or a cycle, is not read.
const MAX_PAPX_CHAIN: usize = 8;

/// Errors from reading a Word 97-2003 binary file.
#[derive(Debug, thiserror::Error, Clone, PartialEq)]
pub enum DocbinError {
    /// The bytes are not a readable compound file (OLE2/CFB container).
    #[error("not a Word document (compound file): {0}")]
    Container(String),
    /// The compound file is readable but is not a Word 97-2003 document.
    #[error("not a Word 97-2003 document: {0}")]
    NotWord(String),
    /// The document is password-protected and no password was given.
    #[error("this document is protected with a password")]
    PasswordRequired,
    /// The password does not open the document.
    #[error("the password is incorrect")]
    WrongPassword,
    /// The document is encrypted in a way WordCraft can't read (AES, an external provider, an
    /// unknown header).
    #[error("encrypted document: {0}")]
    Encryption(String),
    /// The input exceeds a safety limit (stream size, piece count…).
    #[error("limit exceeded: {0}")]
    Limit(String),
    /// A structure is malformed beyond recovery.
    #[error("malformed document: {0}")]
    Malformed(String),
}

/// Is this `.doc` password-protected (XOR obfuscation, RC4 or RC4 CryptoAPI)? False for
/// anything that is not a readable Word 97-2003 file.
pub fn is_encrypted(bytes: &[u8]) -> bool {
    let Ok(comp) = open_container(bytes) else { return false };
    stream(&comp, "WordDocument").ok().flatten().is_some_and(|w| fib::peek_encryption(&w).is_some())
}

/// Open the compound file around a `.doc` with `craft-cfb`, which bounds the directory and the
/// streams it reads.
fn open_container(bytes: &[u8]) -> Result<craft_cfb::CompoundFile<'_>, DocbinError> {
    craft_cfb::CompoundFile::open_with(bytes, craft_cfb::Limits { max_stream_size: MAX_STREAM, ..craft_cfb::Limits::default() })
        .map_err(|e| DocbinError::Container(e.to_string()))
}

/// Caps on what one `.doc` read may materialise.
///
/// The character budget is also capped at twice the `WordDocument` stream size so an aliased
/// piece or story table cannot multiply a small stream past that limit either. Exceeding either
/// limit fails the read with [`DocbinError::Limit`] instead of returning truncated text.
///
/// [`Limits::default`] gives the ceilings [`read`] uses. [`read_with_limits`] takes any values,
/// so a caller may raise the caps above those defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Most characters materialised across every story walk (body, headers, notes, text boxes).
    pub max_chars: u64,
    /// Most paragraph and cell marks across every story walk.
    pub max_paragraphs: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { max_chars: MAX_TOTAL_CHARS, max_paragraphs: MAX_PARAGRAPHS }
    }
}

/// Read a `.doc` (Word 97-2003 binary) file into a [`Document`]. A password-protected file
/// gives [`DocbinError::PasswordRequired`]; see [`read_with_password`].
pub fn read(bytes: &[u8]) -> Result<Document, DocbinError> {
    read_with_password(bytes, None)
}

/// [`read`] for a file that may be password-protected: it is checked against the file's stored
/// verifier ([`DocbinError::WrongPassword`] when it does not match) and then decrypted. The
/// password is ignored for an unprotected file.
pub fn read_with_password(bytes: &[u8], password: Option<&str>) -> Result<Document, DocbinError> {
    read_with_limits(bytes, password, Limits::default())
}

/// [`read_with_password`] with caller-chosen [`Limits`]. The caps are not clamped to the
/// defaults, so a caller may raise them above what [`read`] allows.
pub fn read_with_limits(bytes: &[u8], password: Option<&str>, limits: Limits) -> Result<Document, DocbinError> {
    read_all(bytes, password, limits).map(|(doc, _)| doc)
}

/// What [`read_with_password`] leaves out of this file.
pub fn unread(bytes: &[u8], password: Option<&str>) -> Result<Unread, DocbinError> {
    read_all(bytes, password, Limits::default()).map(|(_, unread)| unread)
}

fn read_all(bytes: &[u8], password: Option<&str>, limits: Limits) -> Result<(Document, Unread), DocbinError> {
    let comp = open_container(bytes)?;
    let mut word = stream(&comp, "WordDocument")?.ok_or_else(|| DocbinError::NotWord("no WordDocument stream".into()))?;
    if word.len() as u64 > MAX_STREAM {
        return Err(DocbinError::Limit(format!("WordDocument stream is {} bytes", word.len())));
    }
    if word6::is_word6(&word) {
        return read_word6(&comp, &word, limits);
    }
    let enc = fib::peek_encryption(&word);
    // The FIB names the Table stream (0Table or 1Table); fall back to whichever exists,
    // since files written by other writers sometimes carry the wrong bit.
    let which = if let Some(e) = enc { e.which_tbl_stm } else { fib::Fib::parse(&word)?.which_tbl_stm };
    let named = if which { "1Table" } else { "0Table" };
    let other = if which { "0Table" } else { "1Table" };
    let mut table = match stream(&comp, named)? {
        Some(t) => t,
        None => stream(&comp, other)?.unwrap_or_default(),
    };
    if table.len() as u64 > MAX_STREAM {
        return Err(DocbinError::Limit(format!("Table stream is {} bytes", table.len())));
    }
    let mut data = stream(&comp, "Data")?.unwrap_or_default();
    if data.len() as u64 > MAX_STREAM {
        return Err(DocbinError::Limit(format!("Data stream is {} bytes", data.len())));
    }
    if let Some(e) = enc {
        // Verify the password first; only then is anything decrypted.
        let password = password.ok_or(DocbinError::PasswordRequired)?;
        let cipher = crypt::Cipher::open(e.flags, e.lkey, &table, password)?;
        cipher.decrypt_word(&mut word);
        cipher.decrypt_table(&mut table);
        cipher.decrypt_data(&mut data);
    }
    let fib = fib::Fib::parse(&word)?;

    // The piece table locates every character in the WordDocument stream.
    let (fc_clx, lcb_clx) =
        fib.pair(fib::pair::CLX).filter(|(_, lcb)| *lcb > 0).ok_or_else(|| DocbinError::Malformed("the FIB has no piece table (Clx)".into()))?;
    let pieces = piece::PieceTable::parse(&table, fc_clx, lcb_clx)?;

    // Styles, fonts and the formatting bin tables; each is optional in broken files.
    let fonts = fib.pair(fib::pair::STTBF_FFN).map(|(f, l)| stsh::fonts(&table, f, l)).unwrap_or_default();
    let raw_styles = match fib.pair(fib::pair::STSHF) {
        Some((f, l)) => stsh::parse(&table, f, l)?,
        None => Vec::new(),
    };
    let standard_fonts = fib.pair(fib::pair::STSHF).map(|(f, l)| stsh::standard_fonts(&table, f, l)).unwrap_or_default();
    let chpx_bins = match fib.pair(fib::pair::PLCF_BTE_CHPX) {
        Some((f, l)) => Bins::parse(&table, f, l)?,
        None => Bins::parse(&[], 0, 0)?,
    };
    let papx_bins = match fib.pair(fib::pair::PLCF_BTE_PAPX) {
        Some((f, l)) => Bins::parse(&table, f, l)?,
        None => Bins::parse(&[], 0, 0)?,
    };

    let mut doc = Document::new();
    // Word opens Word 97-2003 files in compatibility mode 11 (Word 2003); the model's default
    // 15 would apply Word 2013+ justification and line-breaking rules to them.
    doc.settings.compat_mode = Some(11);
    doc.settings.split_page_break_mark = true;
    let mut page_colour = false;
    if let Some((f, l)) = fib.pair(fib::pair::DOP) {
        let from = f as usize;
        let dop = table.get(from..from.saturating_add(l as usize)).unwrap_or_default();
        dop::read(dop, &mut doc.settings);
        page_colour = dop::shows_background(dop);
    }
    if let Some(core) = metadata::read(&comp) {
        doc.core = core;
    }
    doc.body.clear();
    doc.styles = Arc::new(fmt::stylesheet(&raw_styles, &fonts, standard_fonts));
    doc.numbering = Arc::new(list::parse(&table, &fib, &fonts));
    let sheet: StyleSheet = StyleSheet::clone(&doc.styles);
    let style_ids = style_ids::ids(&raw_styles);
    let revs = rmark::Revisions::new(&table, &fib);
    let sects = sections::parse(&word, &table, &fib, &revs);
    let stories = sections::header_stories(&table, &fib);
    // Subdocument layout in the CP space: main document, footnotes, headers, comments,
    // endnotes, text boxes, header text boxes.
    // Story ranges from the Table stream are hostile: each is clamped to its subdocument's
    // length here and to the last piece's CP inside `walk`.
    let ftn_base = fib.ccp.text;
    let hdd_base = fib.ccp.text.saturating_add(fib.ccp.ftn);
    let edn_base = hdd_base.saturating_add(fib.ccp.hdd).saturating_add(fib.ccp.atn);
    let mut pics = media::Pictures::for_input(word.len().saturating_add(data.len()));
    // Every materialised character comes from at least one byte of the WordDocument stream, so a
    // legitimate document's total text (body plus every header, footnote and text box, each read
    // once) cannot exceed its stream. A hostile piece or story table that aliases the same bytes
    // many times can, so the walk is held to twice the stream's size — generous for real files,
    // tight against aliasing — and never past `limits.max_chars`.
    let chars = CharBudget::new(word.len(), limits.max_chars);
    let work = Work::new(MAX_WORK);
    let paragraphs = ParaBudget::new(limits.max_paragraphs);
    // Bookmark CPs are in the whole document's CP space, so every story walk gets them and
    // emits those in its own range: a header's bookmarks lie in the header subdocument.
    let marks = notes::parse_bookmarks(&table, &fib);

    let objects = ole::Objects::new(&comp, enc.is_some());

    let ctx = WalkCtx {
        word: &word,
        data: &data,
        pieces: &pieces,
        chpx_bins: &chpx_bins,
        papx_bins: &papx_bins,
        fonts: &fonts,
        style_ids: &style_ids,
        sheet: &sheet,
        notes: &[],
        comments: &[],
        marks: &marks,
        drawn: &[],
        sect_ends: &[],
        chars: &chars,
        paragraphs: &paragraphs,
        work: &work,
        revs: &revs,
        objects: &objects,
    };

    // Drawings: text box stories become parts first, then the floating shapes and pictures
    // anchored in the main document and the headers, found by their anchor CP while walking.
    let txbx_base = edn_base.saturating_add(fib.ccp.edn);
    let hdr_txbx_base = txbx_base.saturating_add(fib.ccp.txbx);
    let art = fib
        .pair(fib::pair::DGG_INFO)
        .and_then(|(f, l)| table.get(f as usize..(f as usize).saturating_add(l as usize)))
        .map(officeart::content)
        .unwrap_or_default();
    let mut tb_stories = std::collections::HashMap::new();
    for (pair, base, len) in [(fib::pair::PLCF_TXBX_TXT, txbx_base, fib.ccp.txbx), (fib::pair::PLCF_HDR_TXBX_TXT, hdr_txbx_base, fib.ccp.hdr_txbx)] {
        for (spid, ab) in drawing::textbox_stories(&table, fib.pair(pair)) {
            let Some((a, b)) = story(base, len, ab) else { continue };
            if doc.parts.len() >= MAX_PARTS || tb_stories.contains_key(&spid) {
                continue;
            }
            let blocks = guarded_story_blocks(&ctx, a, b, &mut pics)?;
            tb_stories.insert(spid, doc.add_part(PartKind::TextBox, blocks));
        }
    }
    if let Some(behind) = art.background.as_ref().map(|sp| &sp.props).filter(|p| page_colour && p.filled != Some(false)) {
        doc.settings.page_color = behind.fill_color.filter(|c| *c != craft_wordmodel::Rgb::WHITE);
    }
    let build = drawing::Build { bstore: &art.bstore, delay: &word, stories: &tb_stories, doc: std::cell::RefCell::new(&mut doc) };
    let mut drawn = drawing::anchors(&table, fib.pair(fib::pair::PLC_SPA_MOM), 0, &art.main, false, &build, &mut pics);
    drawn.extend(drawing::anchors(&table, fib.pair(fib::pair::PLC_SPA_HDR), hdd_base, &art.header, true, &build, &mut pics));
    drawn.sort_by_key(|(cp, _)| *cp);
    let ctx = WalkCtx { drawn: &drawn, ..ctx };

    // Header and footer parts: skip the six separator stories, then six stories per section
    // in the order even header, odd (default) header, even footer, odd (default) footer,
    // first header, first footer. Empty stories inherit from the previous section.
    let mut hf_ids: Vec<(usize, usize, u32)> = Vec::new();
    for si in 0..sects.len() {
        for k in 0..6usize {
            let Some(&ab) = stories.get(6 + si * 6 + k) else { break };
            let Some((a, b)) = story(hdd_base, fib.ccp.hdd, ab) else { continue };
            if doc.parts.len() >= MAX_PARTS {
                continue;
            }
            let kind = match k {
                0 | 1 | 4 => PartKind::Header,
                _ => PartKind::Footer,
            };
            let blocks = guarded_story_blocks(&ctx, a, b, &mut pics)?;
            if !blocks.is_empty() {
                let id = doc.add_part(kind, blocks);
                hf_ids.push((si, k, id));
            }
        }
    }

    // Footnote and endnote stories: each text range becomes a part; the reference CPs then
    // link to the part ids during the main walk.
    let mut note_links: Vec<(u32, NoteKind, u32)> = Vec::new();
    for (cp, ab) in notes::parse_notes(&table, &fib, fib::pair::PLCF_FND_REF, fib::pair::PLCF_FND_TXT) {
        let Some((a, b)) = story(ftn_base, fib.ccp.ftn, ab) else { continue };
        let own = own_mark(&ctx, a, b).map(|at| (at, NoteKind::Footnote, next_part(&doc)));
        let blocks = story_blocks(&WalkCtx { notes: own.as_slice(), ..ctx }, a, b, &mut pics)?;
        if !blocks.is_empty() && doc.parts.len() < MAX_PARTS {
            let id = doc.add_part(PartKind::Footnote, blocks);
            note_links.push((cp, NoteKind::Footnote, id));
        }
    }
    for (cp, ab) in notes::parse_notes(&table, &fib, fib::pair::PLCF_END_REF, fib::pair::PLCF_END_TXT) {
        let Some((a, b)) = story(edn_base, fib.ccp.edn, ab) else { continue };
        let own = own_mark(&ctx, a, b).map(|at| (at, NoteKind::Endnote, next_part(&doc)));
        let blocks = story_blocks(&WalkCtx { notes: own.as_slice(), ..ctx }, a, b, &mut pics)?;
        if !blocks.is_empty() && doc.parts.len() < MAX_PARTS {
            let id = doc.add_part(PartKind::Endnote, blocks);
            note_links.push((cp, NoteKind::Endnote, id));
        }
    }
    // Comments: their stories become parts too; the main walk marks the text each is on.
    let atn_base = hdd_base.saturating_add(fib.ccp.hdd);
    let mut comment_marks: Vec<(u32, u8, InlineObject)> = Vec::new();
    for (i, c) in notes::parse_comments(&table, &fib).into_iter().enumerate() {
        let Some((a, b)) = story(atn_base, fib.ccp.atn, c.story) else { continue };
        if doc.parts.len() >= MAX_PARTS {
            break;
        }
        let blocks = story_blocks(&ctx, a, b, &mut pics)?;
        let id = i as u32;
        let part = doc.add_part(PartKind::Comment, blocks);
        let parent = c.parent.map(|p| p as u32).filter(|p| doc.comments.contains_key(p));
        let date = rmark::dttm_iso(c.dttm);
        doc.comments.insert(id, craft_wordmodel::Comment { author: c.author, initials: c.initials, date, parent, part, ..Default::default() });
        // What ends at a character goes before what starts there, unless it is the same comment.
        let (from, to) = c.on;
        comment_marks.push((from, 1, InlineObject::CommentStart { id }));
        comment_marks.push((to, if from == to { 1 } else { 0 }, InlineObject::CommentEnd { id }));
    }
    comment_marks.sort_by_key(|(cp, order, _)| (*cp, *order));
    // Sorted so the main walk finds each reference by binary search.
    note_links.sort_by_key(|(cp, _, _)| *cp);
    let mut sect_ends: Vec<u32> = sects.iter().map(|s| s.end_cp).collect();
    sect_ends.sort_unstable();
    let ctx = WalkCtx { notes: &note_links, comments: &comment_marks, sect_ends: &sect_ends, ..ctx };

    // Sections: each section's properties attach to the paragraph that ends it (its story of
    // header/footer parts included); the section reaching the end of the text is the final one.
    let mut paras = walk(&ctx, 0, fib.ccp.text, &mut pics);
    ctx.check_budgets()?;
    // The first paragraph ending at each CP, found once rather than by a scan per section.
    let mut ending: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    for (i, p) in paras.iter().enumerate() {
        ending.entry(p.end_cp).or_insert(i);
    }
    let last = sects.last().map(|s| s.props.clone());
    for (si, sec) in sects.iter().enumerate() {
        let mut props = sec.props.clone();
        let id_of = |k: usize| hf_ids.iter().find(|(s, kk, _)| *s == si && *kk == k).map(|(_, _, id)| *id);
        props.headers = HeaderSet { even: id_of(0), default: id_of(1), first: id_of(4) };
        props.footers = HeaderSet { even: id_of(2), default: id_of(3), first: id_of(5) };
        let is_final = si + 1 == sects.len() || sec.end_cp >= fib.ccp.text;
        if is_final {
            continue; // handled below through `last`
        }
        if let Some(p) = ending.get(&sec.end_cp).and_then(|&i| paras.get_mut(i)) {
            p.para.section = Some(Box::new(props));
        }
    }
    if let Some(mut l) = last {
        let si = sects.len().saturating_sub(1);
        let id_of = |k: usize| hf_ids.iter().find(|(s, kk, _)| *s == si && *kk == k).map(|(_, _, id)| *id);
        l.headers = HeaderSet { even: id_of(0), default: id_of(1), first: id_of(4) };
        l.footers = HeaderSet { even: id_of(2), default: id_of(3), first: id_of(5) };
        doc.last_section = l;
    }

    let fields = work.fields.get();
    let unread = Unread {
        embedded: fields.embedded,
        equations: fields.equations,
        form_fields: fields.form_fields,
        comments: notes::comments(&table, &fib).saturating_sub(doc.comments.len()),
        ..pics.unread
    };
    objects.finish(&mut doc, &pics.media);
    doc.media.extend(pics.media);
    doc.revisions = revs.take();
    doc.body = table::assemble(paras);
    drawing::finish_inline_art(&mut doc, &pics.arts);
    doc.ensure_nonempty();
    doc.unstyle_toc_links();
    doc.take_box_sides_of_styles();
    work.log();
    Ok((doc, unread))
}

/// Read a Word 6.0/95 file ([`word6`]): its main text, with its character and paragraph
/// formatting and table rows translated to Word 97 sprms, through the same walk as a Word 97 file.
/// Its paragraph styles are read too; character styles and the other stories are not yet, and a
/// section mark reads as a page break.
fn read_word6(comp: &craft_cfb::CompoundFile<'_>, word: &[u8], limits: Limits) -> Result<(Document, Unread), DocbinError> {
    let fib = word6::Fib6::parse(word)?;
    let content = word6::content(word, &fib)?;
    let mut doc = Document::new();
    // Word opens these files in compatibility mode 11 too.
    doc.settings.compat_mode = Some(11);
    doc.settings.split_page_break_mark = true;
    if let Some(core) = metadata::read(comp) {
        doc.core = core;
    }
    doc.body.clear();
    // The paragraph styles, built as for Word 97 files from their translated formatting.
    doc.styles = Arc::new(fmt::stylesheet(&content.styles, &content.fonts, stsh::StandardFonts::default()));
    let sheet: StyleSheet = StyleSheet::clone(&doc.styles);
    let style_ids = style_ids::ids(&content.styles);
    // As for Word 97 files: the text read can't exceed twice the stream, nor `limits.max_chars`.
    let chars = CharBudget::new(word.len(), limits.max_chars);
    let work = Work::new(MAX_WORK);
    let paragraphs = ParaBudget::new(limits.max_paragraphs);
    let mut pics = media::Pictures::for_input(word.len());
    let revs = rmark::Revisions::none();
    let objects = ole::Objects::new(comp, true);
    let ctx = WalkCtx {
        word,
        data: &[],
        pieces: &content.pieces,
        chpx_bins: &content.chpx,
        papx_bins: &content.papx,
        fonts: &content.fonts,
        style_ids: &style_ids,
        sheet: &sheet,
        notes: &[],
        comments: &[],
        marks: &[],
        drawn: &[],
        sect_ends: &[],
        chars: &chars,
        paragraphs: &paragraphs,
        work: &work,
        revs: &revs,
        objects: &objects,
    };
    let paras = walk(&ctx, 0, fib.ccp_text, &mut pics);
    ctx.check_budgets()?;
    doc.body = table::assemble(paras);
    doc.ensure_nonempty();
    work.log();
    let fields = work.fields.get();
    let unread = Unread {
        embedded: fields.embedded,
        equations: fields.equations,
        form_fields: fields.form_fields,
        ..fib.unread(word)
    };
    Ok((doc, unread))
}

/// The id [`Document::add_part`] gives the next part.
fn next_part(doc: &Document) -> u32 {
    doc.parts.keys().next_back().map_or(1, |last| last.saturating_add(1))
}

/// Where the note in `a..b` has its own number: the 0x02 that its text starts with.
fn own_mark(ctx: &WalkCtx<'_>, a: u32, b: u32) -> Option<u32> {
    let mut cp = a;
    while cp < b {
        match ctx.pieces.char_at(ctx.word, cp) {
            Ok(('\u{2}', _)) => return Some(cp),
            // Other special characters and spaces may come before it, no text.
            Ok((c, units)) if c <= ' ' && c != '\r' => cp = cp.saturating_add(units.max(1)),
            _ => return None,
        }
    }
    None
}

/// Walks one story into blocks. A walk that spent a shared budget is refused before its partial
/// list is assembled, so a flood does not build blocks it will throw away.
fn story_blocks(ctx: &WalkCtx<'_>, a: u32, b: u32, pics: &mut media::Pictures) -> Result<craft_wordmodel::Blocks, DocbinError> {
    let paras = walk(ctx, a, b, pics);
    ctx.check_budgets()?;
    Ok(table::assemble(paras))
}

/// The blocks of a header, footer or text box story without its guard paragraph mark. [MS-DOC] 2.3.3: a
/// non-empty header story ends with a paragraph mark that only separates it from the next story
/// and is not part of its contents, so a one-line header is stored as `text\r\r`. Laid out, the
/// guard would add an empty paragraph to every header and footer and push the body down when
/// the header reaches past the top margin (#5922). A text box's story ends with one too: without
/// it a box that fits its text comes to the height Word wrote for it.
///
/// Only an empty last paragraph after an ordinary one is dropped: a story that is nothing but a
/// mark stays a part (an empty header, not one linked to the previous section), and a mark right
/// after a table row stays the paragraph that closes the table.
fn guarded_story_blocks(ctx: &WalkCtx<'_>, a: u32, b: u32, pics: &mut media::Pictures) -> Result<craft_wordmodel::Blocks, DocbinError> {
    let mut paras = walk(ctx, a, b, pics);
    ctx.check_budgets()?;
    let outside_table = |p: &table::ParaOut| p.row.as_ref().is_none_or(|r| !r.in_table && !r.ttp && !r.cell_mark);
    // Bookmark boundaries at the guard's CP sit in the guard paragraph as U+FFFC objects. They
    // do not make it content: they move to the previous paragraph, so the bookmark keeps its
    // range, and the guard goes.
    let is_mark = |o: &InlineObject| matches!(o, InlineObject::BookmarkStart { .. } | InlineObject::BookmarkEnd { .. });
    if let [.., prev, last] = paras.as_slice() {
        let only_marks = last.para.objects.iter().all(is_mark)
            && last.para.text.chars().count() == last.para.objects.len()
            && last.para.text.chars().all(|c| c == '\u{FFFC}');
        let guard = outside_table(last) && only_marks && last.para.section.is_none();
        if guard
            && outside_table(prev)
            && let Some(last) = paras.pop()
            && let Some(prev) = paras.last_mut()
        {
            for run in last.para.runs {
                match prev.para.runs.last_mut() {
                    Some(r) if r.props == run.props => r.len += run.len,
                    _ => prev.para.runs.push(run),
                }
            }
            prev.para.text.push_str(&last.para.text);
            prev.para.objects.extend(last.para.objects);
        }
    }
    Ok(table::assemble(paras))
}

/// A story's CP range `[a, b)`, relative to a subdocument starting at `base` with `len`
/// CPs, as absolute CPs clamped to that subdocument; `None` when empty.
fn story(base: u32, len: u32, (a, b): (u32, u32)) -> Option<(u32, u32)> {
    let (a, b) = (a.min(len), b.min(len));
    if b <= a {
        return None;
    }
    Some((base.checked_add(a)?, base.checked_add(b)?))
}

/// The properties a PAPX that is only a `sprmPHugePapx` stands for, read from the Data stream: a
/// `PrcData` is a two-byte byte count and then a grpprl, and it may begin with another
/// `sprmPHugePapx` or `sprmPTableProps` whose record is read in turn ([MS-DOC] §2.6.2). A reference
/// counts only as the first sprm of its array. Each record is charged to `work`.
///
/// `None` when `papx` is not such a PAPX, or when the chain can't be read: a reference that points
/// outside the stream, a chain longer than [`MAX_PAPX_CHAIN`] or one that loops, or a spent work
/// budget. The mark then keeps the PAPX it has.
fn expand_papx<'d>(data: &'d [u8], papx: &'d [u8], work: &Work) -> Option<&'d [u8]> {
    let mut props = papx;
    for hop in 0..=MAX_PAPX_CHAIN {
        // The PAPX itself starts the chain only with a `sprmPHugePapx`; a `sprmPTableProps` beside
        // the `sprmTDefTable` this reader uses is left as it is.
        let reference = sprm::iter(props).next().filter(|p| p.op == P_HUGE_PAPX || (hop > 0 && p.op == P_TABLE_PROPS));
        let Some(prl) = reference else {
            return (hop > 0).then_some(props);
        };
        if hop == MAX_PAPX_CHAIN {
            return None;
        }
        let [a, b, c, d, ..] = *prl.operand else { return None };
        let at = u32::from_le_bytes([a, b, c, d]) as usize;
        let body = at.checked_add(2)?;
        let cb = u16::from_le_bytes(data.get(at..body)?.try_into().ok()?) as usize;
        props = data.get(body..body.checked_add(cb)?)?;
        if !work.charge(props.len() as u64, Cost::ParagraphProps) {
            return None;
        }
    }
    None
}

/// The paragraph style the sprms name with a `sprmPIstd`, the last one winning.
fn papx_istd(props: &[u8]) -> Option<u16> {
    let prl = sprm::iter(props).filter(|p| p.op == P_ISTD).last()?;
    let [a, b, ..] = *prl.operand else { return None };
    Some(u16::from_le_bytes([a, b]))
}

/// Everything the walker needs besides its CP range.
struct WalkCtx<'a> {
    word: &'a [u8],
    data: &'a [u8],
    pieces: &'a PieceTable,
    chpx_bins: &'a Bins,
    papx_bins: &'a Bins,
    fonts: &'a [String],
    /// The model's id of each style, by its index.
    style_ids: &'a [String],
    sheet: &'a StyleSheet,
    /// (reference CP in the main document, kind, part id) for notes.
    notes: &'a [(u32, NoteKind, u32)],
    /// Where the comments start and end in the main document, sorted.
    comments: &'a [(u32, u8, InlineObject)],
    /// Bookmark boundaries (CPs in the whole document, every story), sorted for a sequential walk.
    marks: &'a [(u32, notes::Mark)],
    /// Floating shapes and pictures by anchor CP (absolute), sorted.
    drawn: &'a [(u32, InlineObject)],
    /// Where sections end (main-document CPs, sorted): the section mark (0x0C) just before
    /// each ends the section's last paragraph, it isn't a page break inside it.
    sect_ends: &'a [u32],
    /// Characters still allowed across every story walk of this document. Story ranges (headers,
    /// footnotes, text boxes) are hostile and can each span a whole subdocument, so thousands of
    /// them could otherwise materialise the same text thousands of times; this bounds the total.
    chars: &'a CharBudget,
    /// Paragraph and cell marks still allowed across every story walk ([`Limits::max_paragraphs`]).
    paragraphs: &'a ParaBudget,
    /// Repeated-work bytes left ([`MAX_WORK`]), and what they left out.
    work: &'a Work,
    /// Tracked insertions and deletions met so far.
    revs: &'a rmark::Revisions,
    /// The files, equations and controls behind some pictures.
    objects: &'a ole::Objects<'a>,
}

impl WalkCtx<'_> {
    fn check_budgets(&self) -> Result<(), DocbinError> {
        if self.paragraphs.exceeded.get() {
            return Err(self.paragraphs.limit_error());
        }
        if self.chars.exceeded.get() {
            return Err(self.chars.limit_error());
        }
        Ok(())
    }
}

/// Characters still allowed across every story walk of this document, and whether a walk ran into
/// the end of them (the read then fails with [`DocbinError::Limit`]).
struct CharBudget {
    left: std::cell::Cell<u64>,
    exceeded: std::cell::Cell<bool>,
    cap: u64,
    aliased: bool,
}

impl CharBudget {
    fn new(word_len: usize, max_chars: u64) -> Self {
        let stream_cap = (word_len as u64).saturating_mul(2);
        let aliased = stream_cap <= max_chars;
        let cap = stream_cap.min(max_chars);
        Self { left: std::cell::Cell::new(cap), exceeded: std::cell::Cell::new(false), cap, aliased }
    }

    /// Spends one character; false (and the overrun noted) when none are left.
    fn spend(&self) -> bool {
        match self.left.get().checked_sub(1) {
            Some(left) => {
                self.left.set(left);
                true
            }
            None => {
                self.exceeded.set(true);
                false
            }
        }
    }

    fn limit_error(&self) -> DocbinError {
        if self.aliased {
            DocbinError::Limit(format!("the document's text repeats more than {} characters", self.cap))
        } else {
            DocbinError::Limit(format!("the document has more than {} characters", self.cap))
        }
    }
}

/// The paragraph and cell marks still allowed in this document, and whether a walk ran into
/// the end of them (the read then fails).
struct ParaBudget {
    left: std::cell::Cell<usize>,
    exceeded: std::cell::Cell<bool>,
    cap: usize,
}

impl ParaBudget {
    fn new(max_paragraphs: usize) -> Self {
        Self { left: std::cell::Cell::new(max_paragraphs), exceeded: std::cell::Cell::new(false), cap: max_paragraphs }
    }

    /// Spends one mark; false (and the overrun noted) when none are left.
    fn spend(&self) -> bool {
        match self.left.get().checked_sub(1) {
            Some(left) => {
                self.left.set(left);
                true
            }
            None => {
                self.exceeded.set(true);
                false
            }
        }
    }

    fn limit_error(&self) -> DocbinError {
        DocbinError::Limit(format!("the document has more than {} paragraphs and table cells", self.cap))
    }
}

/// State while assembling one paragraph from per-CP formatting.
#[derive(Default)]
struct ParaBuild {
    text: String,
    runs: Vec<Run>,
    props: craft_wordmodel::props::ParaProps,
    mark: CharProps,
    /// Which resolved formatting ([`FmtState::generation`]) the last character came from, while
    /// the last run is still the one it extended: the same generation means equal properties.
    run_gen: Option<u64>,
    /// Inline objects, each anchored at a U+FFFC pushed into `text`.
    objects: Vec<InlineObject>,
}

impl ParaBuild {
    fn push(&mut self, c: char, props: CharProps) {
        self.run_gen = None;
        let len = c.len_utf8();
        match self.runs.last_mut() {
            Some(r) if r.props == props => r.len += len,
            _ => self.runs.push(Run { len, props }),
        }
        self.text.push(c);
    }

    /// [`ParaBuild::push`] for properties that are resolved once and shared by many characters:
    /// they are cloned only when a run starts, and not even compared while `generation` stays
    /// the same.
    fn push_shared(&mut self, c: char, props: &CharProps, generation: u64) {
        let len = c.len_utf8();
        match self.runs.last_mut() {
            Some(r) if self.run_gen == Some(generation) || r.props == *props => r.len += len,
            _ => self.runs.push(Run { len, props: props.clone() }),
        }
        self.run_gen = Some(generation);
        self.text.push(c);
    }

    /// Append `c` to the current run, whose properties the caller knows it matches.
    fn extend(&mut self, c: char) {
        if let Some(r) = self.runs.last_mut() {
            r.len += c.len_utf8();
        }
        self.text.push(c);
    }
}

/// One story walk's bookmark boundaries: only those in its own range, since the CPs are in the
/// whole document's CP space and those before the range belong to earlier stories.
struct MarkWalk<'a> {
    marks: std::iter::Peekable<std::slice::Iter<'a, (u32, notes::Mark)>>,
    /// Bookmarks this walk started and has not ended, by name. A story's last CP is the next
    /// one's first, so an end found there closes a bookmark of the story before and is left out;
    /// what is still open when the walk stops is closed at its end ([`MarkWalk::close_open`]).
    open: std::collections::BTreeMap<&'a str, usize>,
    /// Pays for each bookmark copied ([`Cost::Bookmark`]).
    work: &'a Work,
}

impl<'a> MarkWalk<'a> {
    fn new(marks: &'a [(u32, notes::Mark)], cp_start: u32, work: &'a Work) -> Self {
        let first = marks.partition_point(|(mcp, _)| *mcp < cp_start);
        MarkWalk { marks: marks[first..].iter().peekable(), open: std::collections::BTreeMap::new(), work }
    }

    /// Emit the boundaries up to `cp` as inline objects. `<=` so a boundary inside a skipped
    /// stretch is still emitted (late) rather than blocking every later one.
    ///
    /// A start is charged for itself and its end together, so a start emitted always has its
    /// end paid for; a start the budget refuses is not opened, and its end is then left out too.
    fn emit_through(&mut self, cp: u32, pb: &mut ParaBuild) {
        while let Some((_, m)) = self.marks.next_if(|(mcp, _)| *mcp <= cp) {
            let obj = match m {
                notes::Mark::Start(name) => {
                    let pair = 2 * (std::mem::size_of::<InlineObject>() + name.len()) as u64;
                    if !self.work.charge(pair, Cost::Bookmark) {
                        continue;
                    }
                    *self.open.entry(name.as_str()).or_default() += 1;
                    InlineObject::BookmarkStart { name: name.clone() }
                }
                notes::Mark::End(name) => match self.open.get_mut(name.as_str()) {
                    Some(n) if *n > 0 => {
                        *n -= 1;
                        InlineObject::BookmarkEnd { name: name.clone() }
                    }
                    _ => continue,
                },
            };
            pb.push('\u{FFFC}', CharProps::default());
            pb.objects.push(obj);
        }
    }

    /// Ends every bookmark this walk started and did not end, at the end of the walk's text:
    /// in `pb` when it holds text, else in the last paragraph that is not an empty row-end
    /// mark. A walk can stop before an end: at the story's last CP (an end there is the next
    /// story's first), or early when the character budget is spent. The ends were paid for
    /// with their starts.
    ///
    /// An empty row-end (TTP) mark only terminates its row; text in it would make
    /// [`table::assemble`] read it as one more cell, so the ends go into the cell before it.
    fn close_open(self, pb: &mut ParaBuild, out: &mut [ParaOut]) {
        let ends = self.open.into_iter().flat_map(|(name, n)| std::iter::repeat_n(name, n));
        let row_end = |p: &ParaOut| p.para.text.is_empty() && p.row.as_ref().is_some_and(|r| r.ttp);
        let last = out.iter_mut().rev().find(|p| !row_end(p)).filter(|_| pb.text.is_empty());
        let (text, runs, objects) = match last {
            Some(p) => (&mut p.para.text, &mut p.para.runs, &mut p.para.objects),
            None => (&mut pb.text, &mut pb.runs, &mut pb.objects),
        };
        for name in ends {
            match runs.last_mut() {
                Some(r) if r.props == CharProps::default() => r.len += '\u{FFFC}'.len_utf8(),
                _ => runs.push(Run { len: '\u{FFFC}'.len_utf8(), props: CharProps::default() }),
            }
            text.push('\u{FFFC}');
            objects.push(InlineObject::BookmarkEnd { name: name.to_string() });
        }
    }
}

/// Walk a CP range, splitting paragraphs at 0x0D/0x07 marks, applying the direct character
/// formatting of each CP and the paragraph formatting of each mark. Works for the main
/// document and for any subdocument range (headers, footers, notes…). Field characters,
/// note references, bookmarks and inline pictures become inline objects; pictures go into
/// `pics`, which shares one media entry per Data-stream location.
///
/// The range is clamped to the last piece's CP, and unreadable stretches (gaps, truncated
/// pieces) are skipped a whole piece at a time, so the work is bounded by the text that
/// really exists, not by the CP numbers a file claims.
fn walk<'a>(ctx: &WalkCtx<'a>, cp_start: u32, cp_end: u32, pics: &mut media::Pictures) -> Vec<ParaOut> {
    let cp_end = cp_end.min(ctx.pieces.cp_end());
    let mut out = Vec::new();
    let mut pb = ParaBuild::default();
    let mut cp = cp_start;
    let mut marks = MarkWalk::new(ctx.marks, cp_start, ctx.work);
    // Field assembly state: instruction characters are swallowed, the result is kept until
    // the end character, then emitted as one object (hyperlinks keep their result text).
    let mut field: Option<FieldBuild> = None;
    // Range fields (a table of contents) whose `FieldStart` was emitted and whose result flows
    // as ordinary paragraphs until their end character. A field being assembled is always
    // nested inside these, so an end character with no `field` closes the innermost range.
    let mut ranges: Vec<Marker> = Vec::new();
    // Closed ranges, as (start, end); [`keep_whole_ranges`] checks them once the walk is done.
    let mut closed: Vec<(Marker, Marker)> = Vec::new();
    let mut fmt = FmtState::default();
    let mut comments = ctx.comments.iter().peekable();
    while cp < cp_end {
        marks.emit_through(cp, &mut pb);
        while let Some((_, _, mark)) = comments.next_if(|(at, _, _)| *at <= cp) {
            pb.push('\u{FFFC}', CharProps::default());
            pb.objects.push(mark.clone());
        }
        let (c, units) = match ctx.pieces.char_at(ctx.word, cp) {
            Ok(found) => found,
            Err(next) => {
                cp = next;
                continue;
            }
        };
        // Every real character counts against the document-wide budget; once it is spent, stop
        // and fail the read rather than returning truncated text.
        if !ctx.chars.spend() {
            break;
        }
        // A note with a mark of its own has it here instead of the 0x02 of a numbered one.
        if c != '\u{2}'
            && let Ok(at) = ctx.notes.binary_search_by_key(&cp, |(c, _, _)| *c)
            && let Some((_, kind, id)) = ctx.notes.get(at)
        {
            let (custom, end) = custom_mark(ctx, cp, ctx.notes.get(at + 1).map_or(cp_end, |(next, _, _)| *next));
            let mut props = field_props(ctx, cp);
            if let Some((font, _)) = symbol_operand(ctx.chpx_bins.chpx(ctx.word, ctx.pieces.fc_of_cp(cp).unwrap_or(0))).filter(|_| c == '(') {
                props.font = ctx.fonts.get(usize::from(font)).cloned().or(props.font);
            }
            pb.push('\u{FFFC}', props);
            pb.objects.push(InlineObject::NoteRef { kind: *kind, id: *id, custom });
            if end > cp {
                // Its first character is counted already.
                if !(cp + 1..end).all(|_| ctx.chars.spend()) {
                    break;
                }
                cp = end;
                continue;
            }
        }
        // A section mark (0x0C) at a section's end is that section's last paragraph mark.
        let section_mark = c == '\u{C}' && ctx.sect_ends.binary_search(&cp.saturating_add(1)).is_ok();
        match c {
            '\r' | '\u{7}' | '\u{C}' if c != '\u{C}' || section_mark => {
                if !ctx.paragraphs.spend() {
                    break;
                }
                field = field.and_then(|f| split_field(&mut pb, f, ctx.work, (out.len(), &mut ranges)));
                // Paragraph mark: its PAPX covers the FC range of the paragraph it ends, so
                // querying at the mark's own FC finds that paragraph's properties.
                let fc_mark = ctx.pieces.fc_of_cp(cp).unwrap_or(0);
                let (istd, papx) = ctx.papx_bins.papx(ctx.word, fc_mark);
                // A PAPX that is only a `sprmPHugePapx` has istd 0: the style is in the properties it
                // stands for.
                let (istd, papx) = match expand_papx(ctx.data, papx, ctx.work) {
                    Some(props) => (papx_istd(props).unwrap_or(istd), props),
                    None => (istd, papx),
                };
                // The Prm of the piece holding the mark adds its paragraph sprms after the PAPX's
                // ([MS-DOC] §2.4.6.1, step 5), as Word 6/95's fast saves record a paragraph change.
                let extra = prm_paragraph_sprms(ctx.pieces.piece_prm(cp), ctx.work);
                let combined;
                let papx: &[u8] = if extra.is_empty() {
                    papx
                } else {
                    // Re-framed from its Prls, so that a pad byte at its end can't swallow the
                    // first appended opcode.
                    let mut v: Vec<u8> = sprm::iter(papx).flat_map(|p| p.op.to_le_bytes().into_iter().chain(p.operand.iter().copied())).collect();
                    v.extend_from_slice(&extra);
                    combined = v;
                    &combined
                };
                if let Some(id) = ctx.style_ids.get(istd as usize).filter(|id| !id.is_empty()) {
                    pb.props.style = Some(id.clone());
                }
                let mut row = table::decode_with_revs(papx, Some(ctx.revs));
                row.cell_mark = c == '\u{7}';
                // Only table marks keep their table context; a plain paragraph would carry
                // a `RowInfo` (about 300 bytes) it never uses.
                let row = row.is_table().then(|| Box::new(row));
                let style = pb.props.style.as_deref().and_then(|id| ctx.sheet.get(id));
                apply_para_sprms(&mut pb.props, papx, ctx.revs, style.map(|s| &s.para));
                let fc = ctx.pieces.fc_of_cp(cp).unwrap_or(0);
                let chpx = ctx.chpx_bins.chpx(ctx.word, fc);
                let mark_prm = ctx.pieces.piece_prm(cp);
                let base = if inverts(chpx, mark_prm) { style_chars(ctx, istd) } else { None };
                pb.mark = run_props(ctx, chpx, mark_prm, base);
                let done = std::mem::take(&mut pb);
                out.push(ParaOut {
                    para: Box::new(Paragraph {
                        text: done.text,
                        runs: done.runs,
                        props: done.props,
                        mark: done.mark,
                        objects: done.objects,
                        ..Default::default()
                    }),
                    end_cp: cp.saturating_add(1),
                    row,
                });
            }
            // Field begin/separator/end ([MS-DOC] §2.9.84 Plcfld).
            '\u{13}' => {
                match field.as_mut() {
                    Some(f) => {
                        f.depth = f.depth.saturating_add(1);
                        // A field nested in the result shows only its own result: hide its code.
                        if f.sep.is_some() && f.hide_from.is_none() {
                            f.hide_from = Some(f.depth);
                        }
                    }
                    None => field = Some(FieldBuild { depth: 1, instr: String::new(), sep: None, hide_from: None, anchor: field_props(ctx, cp), form: String::new(), object: FieldObject::None }),
                }
                cp = cp.saturating_add(1);
                continue;
            }
            '\u{14}' => {
                match field.take() {
                    // A range field's result is ordinary content: mark its start and let it flow.
                    Some(f) if f.depth == 1 && f.sep.is_none() && is_range_instr(&f.instr) => {
                        ranges.push(Marker::at(out.len(), &pb));
                        pb.push('\u{FFFC}', CharProps::default());
                        pb.objects.push(InlineObject::FieldStart {
                            instr: f.instr.trim().to_string(),
                            locked: false,
                            dirty: false,
                            form: f.form,
                        });
                    }
                    Some(mut f) => {
                        if f.depth == 1 && f.sep.is_none() {
                            f.sep = Some(FieldResult::default());
                            let fc = ctx.pieces.fc_of_cp(cp).unwrap_or(0);
                            if let Some(id) = ole::id(ctx.chpx_bins.chpx(ctx.word, fc)) {
                                f.object = if ctx.objects.lacks(id) { FieldObject::Absent } else { FieldObject::Waiting(id) };
                            }
                        } else if f.hide_from == Some(f.depth) {
                            f.hide_from = None;
                        }
                        field = Some(f);
                    }
                    None => {}
                }
                cp = cp.saturating_add(1);
                continue;
            }
            '\u{15}' => {
                match field.take() {
                    Some(mut f) if f.depth > 1 => {
                        if f.hide_from == Some(f.depth) {
                            f.hide_from = None;
                        }
                        f.depth -= 1;
                        field = Some(f);
                    }
                    Some(f) => finish_field(&mut pb, f, ctx.work),
                    None => {
                        if let Some(start) = ranges.pop() {
                            closed.push((start, Marker::at(out.len(), &pb)));
                            pb.push('\u{FFFC}', anchor_props(ctx, cp));
                            pb.objects.push(InlineObject::FieldEnd);
                        }
                    }
                }
                cp = cp.saturating_add(1);
                continue;
            }
            '\u{1}' => {
                // Inline picture: the CHPX of the anchor carries sprmCPicLocation.
                let fc = ctx.pieces.fc_of_cp(cp).unwrap_or(0);
                let chpx = ctx.chpx_bins.chpx(ctx.word, fc);
                let fc_pic = pic_location(chpx);
                // In a form field's code it stands for the field's definition instead.
                if let Some(f) = field.as_mut().filter(|f| f.depth == 1 && f.sep.is_none() && is_form_instr(&f.instr)) {
                    if let Some(form) = fc_pic.and_then(|at| form::ff_data(ctx.data, at))
                        && ctx.work.charge(form.len() as u64, Cost::FormField)
                    {
                        f.form = form;
                    }
                    cp = cp.saturating_add(1);
                    continue;
                }
                match fc_pic.and_then(|at| pics.get(ctx.data, at)) {
                    Some(p) => {
                        // Every anchor of a picture gets its own copy of the alt text; the
                        // copies are charged to the work budget (#3709).
                        let alt = if ctx.work.charge(p.alt.len() as u64, Cost::AltText) { p.alt.clone() } else { String::new() };
                        let props = run_props(ctx, chpx, ctx.pieces.piece_prm(cp), None);
                        pb.push('\u{FFFC}', props);
                        if p.key.is_empty() {
                            pb.objects.push(InlineObject::Shape {
                                kind: craft_wordmodel::para::ShapeKind::Rectangle,
                                w: p.w,
                                h: p.h,
                                fill: None,
                                stroke: None,
                                stroke_width: 0.0,
                                float: Default::default(),
                                story: p.art.map(drawing::art_place),
                                freeform: None,
                                effects: Default::default(),
                                extra: Default::default(),
                            });
                            cp = cp.saturating_add(1);
                            continue;
                        }
                        let mut image = InlineObject::Image {
                            media: p.key.clone(),
                            w: p.w,
                            h: p.h,
                            alt,
                            float: Default::default(),
                            crop: p.crop,
                            fx: p.fx.clone(),
                            ole: None,
                        };
                        attach_object(ctx, field.as_mut(), &mut image);
                        pb.objects.push(image);
                    }
                    None => {
                        pics.dropped(cp);
                        pics.unread.pictures += usize::from(is_picture(chpx));
                    }
                }
            }
            '\u{8}' => {
                // Drawn object anchor: the floating shape or picture anchored at this CP.
                let at = ctx.drawn.partition_point(|(c, _)| *c < cp);
                // Each copy (a story can be walked more than once) is charged to the work budget
                // by what a clone copies: a picture's alt text, a group with all its members (#3710).
                for (_, obj) in ctx.drawn.get(at..).unwrap_or_default().iter().take_while(|(c, _)| *c == cp) {
                    if !ctx.work.charge(object_cost(obj), Cost::FloatingObject) {
                        continue;
                    }
                    pb.push('\u{FFFC}', anchor_props(ctx, cp));
                    let mut obj = obj.clone();
                    attach_object(ctx, field.as_mut(), &mut obj);
                    pb.objects.push(obj);
                }
            }
            '\u{2}' => {
                // Footnote or endnote reference, with an automatic number.
                let at = ctx.notes.partition_point(|(c, _, _)| *c < cp);
                if let Some((_, kind, id)) = ctx.notes.get(at).filter(|(c, _, _)| *c == cp) {
                    pb.push('\u{FFFC}', field_props(ctx, cp));
                    pb.objects.push(InlineObject::NoteRef { kind: *kind, id: *id, custom: String::new() });
                }
            }
            '\t' => push_formatted(&mut pb, cp, '\t', ctx, field.as_mut(), &mut fmt),
            '\u{B}' => push_formatted(&mut pb, cp, '\n', ctx, field.as_mut(), &mut fmt),
            '\u{C}' => push_formatted(&mut pb, cp, '\u{C}', ctx, field.as_mut(), &mut fmt),
            '\u{E}' => push_formatted(&mut pb, cp, '\u{E}', ctx, field.as_mut(), &mut fmt),
            '\u{1E}' => push_formatted(&mut pb, cp, '\u{2011}', ctx, field.as_mut(), &mut fmt),
            '\u{1F}' => push_formatted(&mut pb, cp, '\u{AD}', ctx, field.as_mut(), &mut fmt),
            // Object anchors, comment references (their marks are in `ctx.comments`) and other special characters are dropped
            // (or handled by later passes).
            c if (c as u32) < 0x20 => {}
            c => push_formatted(&mut pb, cp, c, ctx, field.as_mut(), &mut fmt),
        }
        cp = cp.saturating_add(units);
    }
    marks.close_open(&mut pb, &mut out);
    let tail = !pb.text.is_empty();
    if tail {
        let done = pb;
        out.push(ParaOut {
            para: Box::new(Paragraph { text: done.text, runs: done.runs, props: done.props, mark: done.mark, objects: done.objects, ..Default::default() }),
            end_cp: cp_end,
            row: None,
        });
    }
    keep_whole_ranges(&mut out, ranges, closed);
    // A last paragraph that held nothing but a dropped marker goes with it.
    if tail && out.last().is_some_and(|p| p.para.text.is_empty()) {
        out.pop();
    }
    out
}

/// Where a range-field marker was pushed: the paragraph (its index in the walk's output, which
/// the paragraph being built gets when it ends), its byte offset there and its object index.
/// Text and objects are only appended after it, so the place stays valid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Marker {
    para: usize,
    off: usize,
    obj: usize,
}

impl Marker {
    fn at(para: usize, pb: &ParaBuild) -> Self {
        Marker { para, off: pb.text.len(), obj: pb.objects.len() }
    }
}

/// Keeps only the range fields the model can hold, as whole pairs. Its pairs never cross a block
/// list (a pair opened in a table cell closes in that cell), and a range whose end never came
/// would be closed or dropped differently by each writer. Such a range loses both markers and
/// its result stays ordinary content: a start with no end (the story ended first), and a pair
/// whose start and end land in different block lists once [`table::assemble`] builds the
/// tables. Pairs in the stream nest like brackets, so when every pair kept is in one block list,
/// each block list pairs its markers exactly as the stream did.
fn keep_whole_ranges(out: &mut [ParaOut], open: Vec<Marker>, closed: Vec<(Marker, Marker)>) {
    // Per paragraph, how many cell marks and how many paragraphs outside a table come before it:
    // a cell's paragraphs are consecutive table paragraphs with no cell mark before the last.
    let mut cells = Vec::with_capacity(out.len() + 1);
    let mut plain = Vec::with_capacity(out.len() + 1);
    let (mut c, mut n) = (0usize, 0usize);
    let mut depth = 0;
    for p in out.iter() {
        // A table inside a cell has cells of its own.
        let own = p.row.as_ref().map_or(0, |r| r.depth);
        c += usize::from(own.max(1) != std::mem::replace(&mut depth, own).max(1));
        cells.push(c);
        plain.push(n);
        match &p.row {
            Some(r) => c += usize::from(r.cell_mark || r.inner_cell || r.inner_ttp),
            None => n += 1,
        }
    }
    cells.push(c);
    plain.push(n);
    let in_table = |i: usize| out.get(i).is_some_and(|p| p.row.is_some());
    let one_list = |s: usize, e: usize| {
        s == e
            || match (in_table(s), in_table(e)) {
                (false, false) => true,
                // One cell: no cell mark before the end's paragraph, no paragraph leaving the table.
                (true, true) => cells.get(e) == cells.get(s) && plain.get(e + 1) == plain.get(s),
                _ => false,
            }
    };
    let mut drop: Vec<Marker> = open;
    for (s, e) in closed {
        if !one_list(s.para, e.para) {
            drop.extend([s, e]);
        }
    }
    if drop.is_empty() {
        return;
    }
    drop.sort_unstable();
    for group in drop.chunk_by(|a, b| a.para == b.para) {
        if let Some(p) = group.first().and_then(|m| out.get_mut(m.para)) {
            drop_objects(&mut p.para, group);
        }
    }
}

/// Removes the objects at `at` (one paragraph's markers, in order) in one pass over the text.
fn drop_objects(p: &mut Paragraph, at: &[Marker]) {
    let len = '\u{FFFC}'.len_utf8();
    let at: Vec<&Marker> = at.iter().filter(|m| p.text.get(m.off..).is_some_and(|t| t.starts_with('\u{FFFC}'))).collect();
    let mut text = String::with_capacity(p.text.len());
    let mut from = 0;
    for m in &at {
        text.push_str(p.text.get(from..m.off).unwrap_or_default());
        from = m.off + len;
    }
    text.push_str(p.text.get(from..).unwrap_or_default());
    p.text = text;
    let mut start = 0;
    let mut cut = at.iter().map(|m| m.off).peekable();
    for r in &mut p.runs {
        let end = start + r.len;
        while cut.next_if(|off| *off < end).is_some() {
            r.len = r.len.saturating_sub(len);
        }
        start = end;
    }
    let mut i = 0;
    let mut gone = at.iter().map(|m| m.obj).peekable();
    p.objects.retain(|_| {
        let keep = gone.next_if_eq(&i).is_none();
        i += 1;
        keep
    });
    p.normalize();
}

/// Field assembly: `instr` collects everything before the separator (nested fields
/// flattened), `sep` holds the cached result once the separator was seen.
struct FieldBuild {
    depth: u32,
    instr: String,
    sep: Option<FieldResult>,
    /// The depth of the outermost field nested in the result that is still in its code: while
    /// set, characters belong to that code and are not part of the result.
    hide_from: Option<u32>,
    /// The begin character's revision marks, for the field object's anchor.
    anchor: CharProps,
    /// A form field's definition, as `w:ffData`; empty for the others.
    form: String,
    /// The file, equation or control it shows.
    object: FieldObject,
}

/// The object of an `EMBED` or `CONTROL` field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FieldObject {
    None,
    /// Named by the separator, for the picture that follows.
    Waiting(u32),
    /// Named by the separator, but the file doesn't have it: only its picture is left to read.
    Absent,
    /// Kept with its picture, which then is all there is of the field.
    Kept,
}

/// Gives the picture `obj` in the result of `field` the object the field names.
fn attach_object(ctx: &WalkCtx<'_>, field: Option<&mut FieldBuild>, obj: &mut InlineObject) {
    if let Some(f) = field.filter(|f| f.depth == 1)
        && let FieldObject::Waiting(id) = f.object
        && ctx.objects.attach(obj, id, &f.instr)
    {
        f.object = FieldObject::Kept;
    }
}

/// Fields kept as ranges, as the .docx reader keeps them: those whose result another program
/// writes, with formatting and often several paragraphs (TOCs and citation managers' `ADDIN`
/// fields).
fn is_range_instr(instr: &str) -> bool {
    instr.split_whitespace().next().is_some_and(|k| k.eq_ignore_ascii_case("TOC") || k.eq_ignore_ascii_case("ADDIN"))
}

/// The fields of older forms, which have a definition beside their code.
fn is_form_instr(instr: &str) -> bool {
    matches!(instr.split_whitespace().next(), Some("FORMTEXT" | "FORMCHECKBOX" | "FORMDROPDOWN"))
}

/// A field's cached result: its text and, as runs, the formatting of that text. A run is added
/// only when the formatting changes, so a result of millions of equally formatted characters
/// costs one `CharProps`, not one per character (365 bytes each).
#[derive(Default)]
struct FieldResult {
    text: String,
    /// (byte length in `text`, formatting) in order; adjacent runs differ.
    runs: Vec<(usize, CharProps)>,
}

impl FieldResult {
    fn push(&mut self, c: char, props: CharProps) {
        let len = c.len_utf8();
        match self.runs.last_mut() {
            Some((n, last)) if *last == props => *n += len,
            _ => self.runs.push((len, props)),
        }
        self.text.push(c);
    }
}

/// Bytes a clone of `obj` copies: the object itself plus a picture's alt text, a group with all
/// its members (#3710).
fn object_cost(obj: &InlineObject) -> u64 {
    let shallow = std::mem::size_of::<InlineObject>() as u64;
    match obj {
        InlineObject::Image { alt, .. } => shallow.saturating_add(alt.len() as u64),
        InlineObject::Group { children, .. } => children.iter().fold(shallow, |n, c| n.saturating_add(object_cost(&c.obj))),
        _ => shallow,
    }
}

/// The properties of an object anchor at `cp`: only its revision marks, so a tracked
/// insertion or deletion of a picture, note reference or field survives.
fn anchor_props(ctx: &WalkCtx<'_>, cp: u32) -> CharProps {
    let fc = ctx.pieces.fc_of_cp(cp).unwrap_or(0);
    let mut props = CharProps::default();
    ctx.revs.mark(&mut props, ctx.chpx_bins.chpx(ctx.word, fc), ctx.pieces.piece_prm(cp));
    props
}

/// The mark a note has instead of a number, at `cp`, and where it ends, `limit` at most: a
/// number, one letter or sign, or that sign repeated, in brackets or not. Word writes where it
/// starts, and not how long it is. Empty where there is none.
fn custom_mark(ctx: &WalkCtx<'_>, cp: u32, limit: u32) -> (String, u32) {
    let limit = limit.min(cp.saturating_add(10));
    let mut chars: Vec<(char, u32)> = Vec::new();
    let mut at = cp;
    while at < limit {
        let Ok((c, units)) = ctx.pieces.char_at(ctx.word, at) else { break };
        if c < ' ' {
            break;
        }
        at = at.saturating_add(units);
        chars.push((c, at));
    }
    let Some(&(first, _)) = chars.first() else { return (String::new(), cp) };
    // A symbol stands for the character its formatting gives.
    if first == '('
        && let Some(symbol) = symbol_operand(ctx.chpx_bins.chpx(ctx.word, ctx.pieces.fc_of_cp(cp).unwrap_or(0)))
    {
        return (char::from_u32(u32::from(symbol.1)).unwrap_or('*').to_string(), cp.saturating_add(1));
    }
    let close = match first {
        '[' => chars.iter().position(|(c, _)| *c == ']'),
        '(' => chars.iter().position(|(c, _)| *c == ')'),
        _ => None,
    };
    let len = match close {
        Some(at) => at + 1,
        None if first.is_ascii_digit() => chars.iter().take_while(|(c, _)| c.is_ascii_digit()).count(),
        None => chars.iter().take_while(|(c, _)| *c == first).count(),
    };
    let end = chars.get(len - 1).map_or(cp, |(_, end)| *end);
    (chars.iter().take(len).map(|(c, _)| *c).collect(), end)
}

/// The formatting of the character at `cp`: where a field starts, or the mark of a note.
fn field_props(ctx: &WalkCtx<'_>, cp: u32) -> CharProps {
    let chpx = ctx.chpx_bins.chpx(ctx.word, ctx.pieces.fc_of_cp(cp).unwrap_or(0));
    run_props(ctx, chpx, ctx.pieces.piece_prm(cp), None)
}

/// Emit a finished field: HYPERLINK keeps its result text as a linked run; every other
/// field becomes one inline object with its cached result.
///
/// The target is copied once per run of equally formatted result text, not per character,
/// and each copy is charged to `work` ([`MAX_WORK`]); once that is spent the rest of the
/// result is kept as plain text (#3708).
fn finish_field(pb: &mut ParaBuild, f: FieldBuild, work: &Work) {
    let instr = f.instr.trim().to_string();
    let result = f.sep.unwrap_or_default();
    let kept = f.object == FieldObject::Kept;
    if kept && result.text.is_empty() {
        return;
    }
    if f.form.is_empty() && !kept && f.object != FieldObject::Absent {
        work.field(&instr);
    }
    if let Some((target, tip)) = hyperlink_field(&instr) {
        let cost = (target.len() + tip.as_ref().map_or(0, |t| t.len())) as u64;
        let mut chars = result.text.chars();
        for (len, props) in result.runs {
            let mut linked = props;
            if work.charge(cost, Cost::LinkTarget) {
                (linked.link, linked.link_tooltip) = (Some(target.clone()), tip.clone());
            }
            let mut left = len;
            let Some(first) = chars.next() else { break };
            pb.push(first, linked);
            left = left.saturating_sub(first.len_utf8());
            while left > 0 {
                let Some(c) = chars.next() else { break };
                pb.extend(c);
                left = left.saturating_sub(c.len_utf8());
            }
        }
        return;
    }
    // The formatting of what it shows, as in a DOCX; an empty one keeps its start's.
    let props = result.runs.into_iter().next().filter(|_| !result.text.is_empty()).map_or(f.anchor, |(_, props)| props);
    let mut text = result.text;
    if text.is_empty()
        && let Some(shown) = macro_button_text(&instr)
    {
        text.push_str(shown);
    }
    pb.push('\u{FFFC}', props);
    pb.objects.push(InlineObject::Field { instr, result: text, locked: false, dirty: false, code: false, form: f.form });
}

/// The paragraph `pb` (number `para`) ends within the field `f`: what its result has so far is
/// this paragraph's text, and the rest belongs to the paragraphs after it. A HYPERLINK goes on
/// being assembled, for the link of their text. Any other field becomes one of the `ranges`,
/// begun here, and is no longer assembled: `None`. A field whose instruction, or a field nested in
/// it, goes over the paragraph's end is left as it is.
fn split_field(pb: &mut ParaBuild, mut f: FieldBuild, work: &Work, (para, ranges): (usize, &mut Vec<Marker>)) -> Option<FieldBuild> {
    if f.depth > 1 {
        return Some(f);
    }
    let Some(result) = f.sep.take() else { return Some(f) };
    let instr = f.instr.trim().to_string();
    if hyperlink_target(&instr).is_some() {
        if !work.charge(instr.len() as u64, Cost::LinkTarget) {
            f.sep = Some(result);
            return Some(f);
        }
        finish_field(pb, FieldBuild { depth: 1, instr, sep: Some(result), hide_from: None, anchor: CharProps::default(), form: String::new(), object: FieldObject::None }, work);
        f.sep = Some(FieldResult::default());
        return Some(f);
    }
    if f.form.is_empty() && !matches!(f.object, FieldObject::Kept | FieldObject::Absent) {
        work.field(&instr);
    }
    ranges.push(Marker::at(para, pb));
    pb.push('\u{FFFC}', CharProps::default());
    pb.objects.push(InlineObject::FieldStart { instr, locked: false, dirty: false, form: f.form });
    let mut text = result.text.chars();
    for (len, props) in result.runs {
        let mut left = len;
        while left > 0 {
            let Some(c) = text.next() else { break };
            left = left.saturating_sub(c.len_utf8());
            pb.push(c, props.clone());
        }
    }
    None
}

/// The special character 0x01 with this CHPX stands for a picture.
fn is_picture(chpx: &[u8]) -> bool {
    let on = |op| sprm::iter(chpx).any(|p| p.op == op && p.operand.first() == Some(&1));
    on(C_SPEC) && !on(C_DATA) && !on(C_OLE2) && !on(C_OBJ)
}

/// `sprmCPicLocation` from a CHPX grpprl: the fc of the picture in the Data stream.
fn pic_location(chpx: &[u8]) -> Option<u32> {
    for prl in sprm::iter(chpx) {
        if prl.op == C_PIC_LOCATION {
            return match prl.operand {
                [b0, b1, b2, b3, ..] => Some(u32::from_le_bytes([*b0, *b1, *b2, *b3])),
                _ => None,
            };
        }
    }
    None
}

/// `sprmCSymbol` from a CHPX grpprl: the font table index and the character code of a symbol
/// character ([MS-DOC] §2.6.1, CSymbolOperand).
fn symbol_operand(chpx: &[u8]) -> Option<(u16, u16)> {
    for prl in sprm::iter(chpx) {
        if prl.op == C_SYMBOL
            && let [f0, f1, c0, c1, ..] = prl.operand
        {
            return Some((u16::from_le_bytes([*f0, *f1]), u16::from_le_bytes([*c0, *c1])));
        }
    }
    None
}

/// Resolve the character properties for the character at `cp`: the CHPX grpprl of its FC,
/// plus the piece's Prm, over the paragraph style's base character props. Inside a field,
/// the character is recorded into the instruction or the cached result instead of (or as
/// well as) the visible text.
fn push_formatted<'a>(pb: &mut ParaBuild, cp: u32, c: char, ctx: &WalkCtx<'a>, field: Option<&mut FieldBuild>, st: &mut FmtState<'a>) {
    // The piece and the CHPX run of the previous character usually cover this one too.
    let span = match st.span.filter(|s| s.contains(cp)) {
        Some(s) => Some(s),
        None => {
            st.span = ctx.pieces.span(cp);
            st.span
        }
    };
    let fc = span.and_then(|s| s.fc_at(cp)).unwrap_or(0);
    let run = match st.chpx.filter(|r| r.contains(fc)) {
        Some(r) => r,
        None => {
            let r = ctx.chpx_bins.chpx_run(ctx.word, fc);
            st.chpx = Some(r);
            r
        }
    };
    let grpprl = run.grpprl;
    let prm = span.map_or(0, |s| s.prm());
    let hit = st.memo.as_ref().is_some_and(|m| std::ptr::eq(m.chpx, grpprl) && m.prm == prm && m.until.is_none_or(|end| cp <= end));
    if !hit {
        let piece_prm = ctx.pieces.piece_prm(cp);
        // Only an inverted toggle needs the paragraph's style, which its mark carries.
        let (base, until) = if inverts(grpprl, piece_prm) {
            let (istd, mark) = paragraph_style(ctx, cp);
            (istd.and_then(|i| style_chars(ctx, i)), Some(mark))
        } else {
            (None, None)
        };
        let props = run_props(ctx, grpprl, piece_prm, base);
        st.memo = Some(FmtMemo { chpx: grpprl, prm, until, props });
        st.generation += 1;
    }
    let Some(m) = st.memo.as_ref() else { return };
    // A symbol character (Insert › Symbol) is stored as the placeholder U+0028 with
    // sprmCSymbol carrying the font and the character code ([MS-DOC] §2.6.1).
    let symbol = if c == '(' { symbol_operand(grpprl) } else { None };
    if field.is_none() && symbol.is_none() {
        pb.push_shared(c, &m.props, st.generation);
        return;
    }
    let mut props = m.props.clone();
    let mut c = c;
    if let Some((ftc, xchar)) = symbol {
        if let Some(font) = ctx.fonts.get(usize::from(ftc)) {
            props.font = Some(font.clone());
        }
        if let Some(sym) = char::from_u32(u32::from(xchar)) {
            c = sym;
        }
    }
    match field {
        Some(f) => match f.sep.as_mut() {
            // Inside a field, characters are recorded for the field object instead of shown;
            // `finish_field` emits the visible text (hyperlink runs or one object anchor).
            Some(_) if f.hide_from.is_some() => {}
            Some(result) => result.push(c, props),
            None => f.instr.push(c),
        },
        None => pb.push(c, props),
    }
}

/// What the walk carries from one character to the next while it resolves formatting: the piece
/// and the CHPX run the last character was in (so most characters need no search), and the last
/// formatting resolved.
#[derive(Default)]
struct FmtState<'a> {
    span: Option<piece::PieceSpan<'a>>,
    chpx: Option<fkp::ChpxRun<'a>>,
    memo: Option<FmtMemo<'a>>,
    /// Counts the memo's replacements, so equal values mean the same properties.
    generation: u64,
}

/// The last character formatting resolved, reused while the CHPX, the piece's Prm and, if
/// it matters, the paragraph stay the same, so a Prm grpprl (up to 64 KB) is interpreted once per
/// formatting change, not once per character (#3692).
struct FmtMemo<'a> {
    /// The CHPX grpprl, compared by address: a slice of the WordDocument stream, or of a Word 6.0/95
    /// file's translated runs, both of which stay put for the walk.
    chpx: &'a [u8],
    prm: u16,
    /// The mark of the paragraph whose style the formatting inverts: the next one may have another.
    until: Option<u32>,
    props: CharProps,
}

/// Whether some character formatting may be the opposite of the paragraph style's (a toggle of
/// 0x81, [MS-DOC] §2.9.327).
fn inverts(grpprl: &[u8], prm: PrmRef<'_>) -> bool {
    let any = |g: &[u8]| g.contains(&0x81);
    any(grpprl)
        || match prm {
            PrmRef::Sprm0 { val, .. } => val == 0x81,
            PrmRef::Grpprl { grpprl: Some(g), .. } => any(g),
            _ => false,
        }
}

/// The character formatting of a style, with that of the styles it is based on.
fn style_chars<'c>(ctx: &'c WalkCtx<'_>, istd: u16) -> Option<&'c CharProps> {
    ctx.sheet.get(ctx.style_ids.get(istd as usize)?).map(|s| &s.chr)
}

/// The style of the paragraph `cp` is in, and the CP of its mark.
fn paragraph_style(ctx: &WalkCtx<'_>, mut cp: u32) -> (Option<u16>, u32) {
    let end = ctx.pieces.cp_end();
    while cp < end {
        match ctx.pieces.char_at(ctx.word, cp) {
            Ok(('\r' | '\u{7}', _)) => break,
            Ok(('\u{C}', _)) if ctx.sect_ends.binary_search(&cp.saturating_add(1)).is_ok() => break,
            Ok((_, units)) => cp = cp.saturating_add(units.max(1)),
            Err(next) => cp = next.max(cp.saturating_add(1)),
        }
    }
    let Some(fc) = ctx.pieces.fc_of_cp(cp) else { return (None, cp) };
    let (istd, papx) = ctx.papx_bins.papx(ctx.word, fc);
    (Some(expand_papx(ctx.data, papx, ctx.work).and_then(papx_istd).unwrap_or(istd)), cp)
}

/// The paragraph and table sprms (sgc 1 and 5) of a piece's Prm, as Prls to append to a
/// paragraph's PAPX: a Prm0's single sprm, or those of the Prm1's grpprl. A Prm1 grpprl is
/// charged to `work`, as for [`apply_prm`].
fn prm_paragraph_sprms(prm: PrmRef<'_>, work: &Work) -> Vec<u8> {
    let mut out = Vec::new();
    match prm {
        PrmRef::Sprm0 { isprm, val } => {
            if let Some(op) = sprm::from_prm0(isprm)
                && matches!(Prl { op, operand: &[] }.sgc(), 1 | 5)
            {
                out.extend_from_slice(&op.to_le_bytes());
                out.push(val);
            }
        }
        PrmRef::Grpprl { grpprl: Some(g), .. } => {
            if !work.charge(g.len() as u64, Cost::Formatting) {
                return out;
            }
            for prl in sprm::iter(g).filter(|p| matches!(p.sgc(), 1 | 5)) {
                out.extend_from_slice(&prl.op.to_le_bytes());
                out.extend_from_slice(prl.operand);
            }
        }
        PrmRef::None | PrmRef::Grpprl { grpprl: None, .. } => {}
    }
    out
}

/// Apply paragraph sprms from `papx`, including numbering and tracked formatting revisions
/// (`sprmPWall` + `sprmPPropRMark`). What they leave unsaid of a text frame or of a
/// list is as in the paragraph's `style`.
fn apply_para_sprms(
    props: &mut craft_wordmodel::props::ParaProps,
    papx: &[u8],
    revs: &rmark::Revisions,
    style: Option<&craft_wordmodel::props::ParaProps>,
) {
    let style_frame = style.and_then(|s| s.frame.as_ref());
    let mut list = fmt::ListSprms::default();
    let mut old_para: Option<craft_wordmodel::props::ParaProps> = None;
    let mut para_rmark = rmark::PropRMark::default();
    for prl in sprm::iter(papx) {
        match prl.op {
            P_ILVL | P_ILFO => {
                list.apply(&prl);
                // Taken out of any list, a paragraph has no indents but those that follow.
                if prl.op == P_ILFO && prl.operand == [0, 0] {
                    props.indent_left = style.and_then(|s| s.indent_left).map(|_| 0.0);
                    props.indent_first = style.and_then(|s| s.indent_first).map(|_| 0.0);
                }
            }
            rmark::P_WALL => {
                old_para = if rmark::wall_on(prl.operand) {
                    let mut snap = props.clone();
                    snap.numbering = list.of(style);
                    Some(snap)
                } else {
                    None
                };
            }
            rmark::P_PROP_RMARK | rmark::P_PROP_RMARK_90 => para_rmark.apply(prl.operand),
            _ if prl.sgc() == 1 => {
                if props.frame.is_none() && fmt::is_frame_sprm(prl.op) {
                    props.frame = style_frame.cloned();
                }
                fmt::apply_para(props, &prl);
            }
            _ => {}
        }
    }
    props.frame = props.frame.take().map(craft_docx::without_frame);
    props.numbering = list.of(style);
    if let Some(mut prev) = old_para
        && let Some(rev) = para_rmark.revision(revs)
    {
        prev.num_change = None;
        prev.fmt_change = None;
        props.fmt_change = craft_wordmodel::props::PropChange::boxed(rev, prev);
    }
}

/// The formatting of the text with `grpprl` and `prm`, in a paragraph of a style with the
/// formatting `para` (given where a toggle may invert it), with its character style.
fn run_props(ctx: &WalkCtx<'_>, grpprl: &[u8], prm: PrmRef<'_>, para: Option<&CharProps>) -> CharProps {
    let styled = |istd: u16| {
        let id = ctx.style_ids.get(usize::from(istd))?;
        // Style 10 is the one text has when it has none.
        let style = ctx.sheet.get(id).filter(|s| istd != 10 && s.kind == StyleKind::Character)?;
        ctx.work.charge(id.len() as u64, Cost::Formatting).then_some(style)
    };
    let style_of = |istd: u16| styled(istd).map(|s| s.id.clone());
    // What a toggle inverts is the paragraph's style with the text's own over it: one that has
    // the same formatting takes it away.
    let own = para.and_then(|_| char_istd(grpprl, prm)).and_then(styled);
    let none = CharProps::default();
    let para = para.unwrap_or(&none);
    let Some(own) = own.map(|s| &s.chr) else {
        return char_props_with_revs(grpprl, prm, ctx.fonts, para, &style_of, ctx.work, ctx.revs);
    };
    let either = |a: Option<bool>, b: Option<bool>| Some(a.unwrap_or(false) != b.unwrap_or(false));
    let base = CharProps {
        bold: either(para.bold, own.bold),
        bold_cs: either(para.bold_cs, own.bold_cs),
        italic: either(para.italic, own.italic),
        italic_cs: either(para.italic_cs, own.italic_cs),
        strike: either(para.strike, own.strike),
        caps: either(para.caps, own.caps),
        small_caps: either(para.small_caps, own.small_caps),
        hidden: either(para.hidden, own.hidden),
        emboss: either(para.emboss, own.emboss),
        engrave: either(para.engrave, own.engrave),
        outline: either(para.outline, own.outline),
        shadow: either(para.shadow, own.shadow),
        ..Default::default()
    };
    char_props_with_revs(grpprl, prm, ctx.fonts, &base, &style_of, ctx.work, ctx.revs)
}

/// The character style of text with `grpprl` and `prm` (`sprmCIstd`), the last one it names.
fn char_istd(grpprl: &[u8], prm: PrmRef<'_>) -> Option<u16> {
    let last = |g: &[u8]| sprm::iter(g).filter(|p| p.op == fmt::C_ISTD).last().and_then(|p| Some(u16::from_le_bytes(*p.operand.first_chunk()?)));
    let of_piece = if let PrmRef::Grpprl { grpprl: Some(g), .. } = prm { last(g) } else { None };
    of_piece.or_else(|| last(grpprl))
}

/// Character props from a CHPX grpprl and a piece's Prm, including tracked insertions,
/// deletions, and formatting revisions (`sprmCWall` + `sprmCPropRMark`). `base` is the
/// formatting of the styles, which toggles may invert, and `style_of` gives the id of a character
/// style.
fn char_props_with_revs(
    grpprl: &[u8],
    prm: PrmRef<'_>,
    fonts: &[String],
    base: &CharProps,
    style_of: &dyn Fn(u16) -> Option<String>,
    work: &Work,
    revs: &rmark::Revisions,
) -> CharProps {
    let mut p = CharProps::default();
    let mut old: Option<CharProps> = None;
    let mut prop_rmark = rmark::PropRMark::default();
    let mut apply = |prl: &Prl<'_>| {
        if prl.sgc() != 2 {
            return;
        }
        match prl.op {
            rmark::C_WALL => old = if rmark::wall_on(prl.operand) { Some(p.clone()) } else { None },
            rmark::C_PROP_RMARK90 | rmark::C_PROP_RMARK => prop_rmark.apply(prl.operand),
            fmt::C_ISTD => p.style = prl.operand.first_chunk().and_then(|b| style_of(u16::from_le_bytes(*b))),
            _ => fmt::apply_char(&mut p, prl, base, fonts),
        }
    };
    for prl in sprm::iter(grpprl) {
        apply(&prl);
    }
    match prm {
        PrmRef::None | PrmRef::Grpprl { grpprl: None, .. } => {}
        PrmRef::Sprm0 { isprm, val } => {
            if let Some(op) = sprm::from_prm0(isprm) {
                let operand = [val];
                apply(&Prl { op, operand: &operand });
            }
        }
        PrmRef::Grpprl { grpprl: Some(g), .. } => {
            if work.charge(g.len() as u64, Cost::Formatting) {
                for prl in sprm::iter(g) {
                    apply(&prl);
                }
            }
        }
    }
    revs.mark(&mut p, grpprl, prm);
    if let Some(mut prev) = old
        && let Some(rev) = prop_rmark.revision(revs)
    {
        prev.ins = None;
        prev.del = None;
        prev.link = None;
        prev.fmt_change = None;
        p.fmt_change = craft_wordmodel::props::PropChange::boxed(rev, prev);
    }
    p
}

/// Read a root-level stream fully; `None` if it is absent or cannot be read. A stream larger than
/// [`MAX_STREAM`] is [`DocbinError::Limit`], and nothing is allocated for it.
fn stream(comp: &craft_cfb::CompoundFile<'_>, name: &str) -> Result<Option<Vec<u8>>, DocbinError> {
    match comp.read_path_capped(name, MAX_STREAM) {
        Ok(v) => Ok(Some(v)),
        Err(craft_cfb::Error::LimitExceeded(e)) => Err(DocbinError::Limit(format!("{name} stream: {e}"))),
        Err(_) => Ok(None),
    }
}

#[cfg(test)]
mod tests;
