//! Rich Text Format, read into and written from the word model (`craft_wordmodel::Document`)
//! through the text formats' flow (`craft_flow`). Feature `doc`.
//!
//! WordCraft's RTF reader and writer.
//!
//! Export states everything a paragraph, run, cell or section looks like in full, as Word does,
//! whatever its style gives it, and always names a font and a size. Styles, lists with all their
//! levels, sections, headers, notes and their options, comments, tracked changes, fields and form
//! fields, drawing shapes, embedded files, pictures, tables and the document's properties are
//! written with the words of the RTF 1.9.1 specification; `save` writes them, `save_shape` the
//! drawings.
//!
//! Import is a tolerant reader of groups and destinations. Text comes in the document's code page
//! (`\ansicpg`, `\mac`, `\pc`, `\pca`) or the current font's (`\fcharset`, `\cpg`), and a multibyte
//! code page's bytes stream through one decoder, so a lead byte and its trail byte decode together
//! and what looks like a UTF-8 byte order mark is not taken for one. `import` keeps what the text
//! says apart from its style: text that names its font and size states all its formatting, and
//! `sheet` keeps of it what differs from the style. `parse` gives the text formats' plain flow.
//! Group nesting, picture sizes and the number of notes and comments are capped.
//!
//! What is read but can't be kept (`unread` counts it): pictures without a readable form,
//! equations, embedded files without a picture, notes and comments inside headers.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use craft_wordmodel::props::VAlign;
use craft_wordmodel::{Align, Block, Blocks, Document, InlineObject, Paragraph, Rgb};

use craft_flow::{self as model, Cell, FBlock, FTable, Flow, Fmt, Inline, Kind, ListInfo, Meta, Para, make_img};

use crate::date;
mod export;
mod field;
mod lists;
mod looks;
mod more;
mod object;
mod parse;
mod reader;
mod save;
mod save_shape;
mod shape;
mod sheet;
mod state;
mod styles;
mod text;
mod word;

pub use date::{dttm_to_iso, iso_to_dttm};
pub use export::esc;
pub use more::Unread;
pub use parse::{import, parse, unread};
use reader::Reader;
pub use save::{GENERATOR, export, export_with_generator};
#[cfg(test)]
use state::MAX_SECTIONS;
#[cfg(test)]
use word::hyperlink;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_fields;
#[cfg(test)]
mod tests_shapes;
#[cfg(test)]
mod tests_leaf;
