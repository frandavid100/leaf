//! What the engine corrects while typing, in the groups Preferences offers.
use serde_json::json;
use wordcraft_engine::Session;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Correction {
    /// Curly quotes in place of straight ones.
    Quotes,
    /// Capitals at the start of sentences, cells and days, and mistyped ones.
    Capitals,
    /// Lists from "- " and "1. ", and lines from "---".
    Lists,
    /// Common typos, dashes, fractions and symbols such as (c).
    Replacements,
    /// Links from web addresses.
    Links,
}

impl Correction {
    pub const ALL: [Correction; 5] = [
        Correction::Quotes,
        Correction::Capitals,
        Correction::Lists,
        Correction::Replacements,
        Correction::Links,
    ];

    /// Its name in the preferences file and in widget names.
    pub fn key(self) -> &'static str {
        match self {
            Correction::Quotes => "quotes",
            Correction::Capitals => "capitals",
            Correction::Lists => "lists",
            Correction::Replacements => "replacements",
            Correction::Links => "links",
        }
    }
}

/// All are on until the user turns them off.
pub fn enabled(correction: Correction) -> bool {
    crate::preferences::read()["autocorrect"][correction.key()]
        .as_bool()
        .unwrap_or(true)
}

pub fn set_enabled(correction: Correction, on: bool) -> Result<(), String> {
    let mut saved = crate::preferences::read()["autocorrect"].take();
    if !saved.is_object() {
        saved = json!({});
    }
    saved[correction.key()] = json!(on);
    crate::preferences::update("autocorrect", saved)
}

/// Apply the preferences to a document. Text already typed does not change.
pub fn configure(s: &mut Session) {
    for correction in Correction::ALL {
        apply(s, correction, enabled(correction));
    }
}

pub fn apply(s: &mut Session, correction: Correction, on: bool) {
    let prefs = &mut s.prefs.autocorrect;
    match correction {
        Correction::Quotes => prefs.smart_quotes = on,
        Correction::Capitals => {
            prefs.cap_sentences = on;
            prefs.cap_cells = on;
            prefs.cap_days = on;
            prefs.two_initial_caps = on;
            prefs.caps_lock = on;
        }
        Correction::Lists => {
            prefs.bullets = on;
            prefs.numbering = on;
            prefs.border_lines = on;
        }
        Correction::Replacements => {
            prefs.replace_text = on;
            prefs.fractions = on;
            prefs.ordinals = on;
            prefs.dashes = on;
        }
        Correction::Links => prefs.links = on,
    }
}
