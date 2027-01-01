//! What a file has that the reader leaves out, so that an editor can say so.

use crate::officeart::Sp;

/// How many of each thing [`crate::read`] left out of the document it gave.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unread {
    /// Pictures whose bytes could not be read.
    pub pictures: usize,
    /// Freely drawn shapes, and the text of WordArt.
    pub shapes: usize,
    /// Shadows of pictures, 3D and fills of several colours or with a picture.
    pub effects: usize,
    /// Fills with a pattern.
    pub patterns: usize,
    /// Files and equations behind a picture, which stays.
    pub embedded: usize,
    pub equations: usize,
    /// The options and state of a form's fields, whose text stays.
    pub form_fields: usize,
    pub comments: usize,
    /// Only in Word 6.0/95 files, whose main text alone is read.
    pub headers_footers: usize,
    pub notes: usize,
}

impl Unread {
    /// The shape `sp`, drawn or not.
    pub(crate) fn shape(&mut self, sp: &Sp, drawn: bool) {
        let p = &sp.props;
        if !drawn {
            // A picture that can't be read, or a freeform that shows something.
            if p.pib.is_some() {
                self.pictures += 1;
            } else if p.line != Some(false) || p.filled != Some(false) {
                self.shapes += 1;
            }
            return;
        }
        if matches!(sp.spt, 24..=31 | 136..=175) && !crate::drawing::is_art(sp) {
            self.shapes += 1;
        }
        // A picture's shadow, which the model has no place for.
        if (p.shadow && p.pib.is_some()) || p.solid_3d {
            self.effects += 1;
        }
        if p.pib.is_none() && p.filled != Some(false) {
            match p.fill_type {
                0 | 4..=8 => {}
                3 if p.fill_pib.is_some() => {}
                1 => self.patterns += 1,
                _ => self.effects += 1,
            }
        }
    }

    /// A field whose instruction is `instr`.
    pub(crate) fn field(&mut self, instr: &str) {
        let mut words = instr.split_whitespace();
        match words.next().map(str::to_ascii_uppercase).as_deref() {
            Some("EMBED") if words.next().is_some_and(|w| w.to_ascii_uppercase().starts_with("EQUATION")) => self.equations += 1,
            Some("EMBED") => self.embedded += 1,
            Some("FORMTEXT" | "FORMCHECKBOX" | "FORMDROPDOWN" | "CONTROL") => self.form_fields += 1,
            _ => {}
        }
    }
}
