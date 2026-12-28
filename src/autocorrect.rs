//! What the engine corrects while typing, in the groups Preferences offers.
use serde_json::json;
use wordcraft_engine::Session;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Correction {
    /// Curly quotes in place of straight ones.
    Quotes,
    /// «» as the first quotes in Spanish text.
    SpanishQuotes,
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
    pub const ALL: [Correction; 6] = [
        Correction::Quotes,
        Correction::SpanishQuotes,
        Correction::Capitals,
        Correction::Lists,
        Correction::Replacements,
        Correction::Links,
    ];

    /// Its name in the preferences file and in widget names.
    pub fn key(self) -> &'static str {
        match self {
            Correction::Quotes => "quotes",
            Correction::SpanishQuotes => "spanish-quotes",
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
    s.prefs.autocorrect.entries = engine_entries();
}

pub fn apply(s: &mut Session, correction: Correction, on: bool) {
    let prefs = &mut s.prefs.autocorrect;
    match correction {
        Correction::Quotes => prefs.smart_quotes = on,
        // Leaf reads this one when a quote is typed.
        Correction::SpanishQuotes => {}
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

/// The person's own replacements, such as "tb" for "también".
pub fn replacements() -> Vec<(String, String)> {
    let mut entries: Vec<(String, String)> =
        serde_json::from_value(crate::preferences::read()["own_replacements"].clone())
            .unwrap_or_default();
    let usable = |text: &str| !text.trim().is_empty() && !text.contains(['\n', '\r']);
    entries.retain(|(from, to)| usable(from) && usable(to));
    entries
}

/// The engine compares letters exactly, so "Tb" at the start of a sentence needs its own entry.
pub fn engine_entries() -> Vec<(String, String)> {
    let capital = |text: &str| {
        let mut chars = text.chars();
        let first = chars.next().map(|c| c.to_uppercase().to_string());
        first.unwrap_or_default() + chars.as_str()
    };
    let mut entries = replacements();
    for (from, to) in entries.clone() {
        let from = capital(&from);
        if !entries.iter().any(|(other, _)| *other == from) {
            entries.push((from, capital(&to)));
        }
    }
    entries
}

/// Add or change one. The new text may have spaces; the typed one is a single word.
pub fn add_replacement(from: &str, to: &str) -> Result<(), String> {
    let (from, to) = (from.trim(), to.trim());
    if from.is_empty() || to.is_empty() || from.contains(char::is_whitespace) || from == to {
        return Err(crate::t!("Write one word and the text that replaces it.").into());
    }
    let mut entries = replacements();
    entries.retain(|(other, _)| other != from);
    entries.push((from.into(), to.into()));
    entries.sort_by_key(|(from, _)| from.to_lowercase());
    crate::preferences::update("own_replacements", json!(entries))
}

pub fn remove_replacement(from: &str) -> Result<(), String> {
    let mut entries = replacements();
    entries.retain(|(other, _)| other != from);
    crate::preferences::update("own_replacements", json!(entries))
}

/// The quote that a typed `"` becomes in Spanish text: «» first, and “” inside them.
/// `None` leaves the engine's own rule.
pub fn spanish_quote(s: &Session) -> Option<char> {
    let prefs = &s.prefs.autocorrect;
    if !prefs.enabled
        || !prefs.smart_quotes
        || !crate::dates::language(s)
            .to_ascii_lowercase()
            .starts_with("es")
        || !enabled(Correction::SpanishQuotes)
    {
        return None;
    }
    let caret = s.sel.ordered().0;
    let before = s.doc.para_at(&caret)?.text.get(..caret.off)?;
    let mut open = Vec::new();
    for c in before.chars() {
        match c {
            '«' | '“' => open.push(c),
            '»' if open.contains(&'«') => while open.pop() != Some('«') {},
            '”' if open.last() == Some(&'“') => {
                open.pop();
            }
            _ => {}
        }
    }
    let opening = before
        .chars()
        .next_back()
        .is_none_or(|c| c.is_whitespace() || "([{—–«“¿¡/".contains(c));
    Some(match (opening, open.last()) {
        (true, None) => '«',
        (true, Some(_)) => '“',
        (false, Some('“')) => '”',
        (false, _) => '»',
    })
}
