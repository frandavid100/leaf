//! The ids and the names the model gives a file's styles: a style of Word's own takes those the
//! `.docx` reader gives it (`Heading1`, `Heading 1`), so that commands, contents tables and a copy
//! saved as `.docx` know it; any other keeps the name its author gave it.

use std::collections::HashSet;

use crate::stsh::{RawStyle, built_in_name, built_in_named};

/// A style's id and name in the model, and whether it is one of Word's own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct StyleId {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) built_in: bool,
}

/// The [`StyleId`] of each raw style, all of them different; an empty one for an empty slot.
///
/// A style is Word's own when its `sti` says so, or, in files that give none, when its name is one
/// of Word's. Two styles can claim the same one ("Body Text" and "Body text"): the `sti` decides
/// first, then the spelling, and the other is the author's.
pub(crate) fn style_ids(raw: &[RawStyle]) -> Vec<StyleId> {
    let mut ids = vec![StyleId::default(); raw.len()];
    let mut taken = HashSet::new();
    let by_sti = |st: &RawStyle| built_in_name(st.sti);
    let by_spelling = |st: &RawStyle| built_in_named(st.name.trim()).filter(|n| *n == st.name.trim());
    let by_name = |st: &RawStyle| built_in_named(st.name.trim());
    let claims: [&dyn Fn(&RawStyle) -> Option<&'static str>; 3] = [&by_sti, &by_spelling, &by_name];
    for claim in claims {
        for (st, slot) in raw.iter().zip(&mut ids) {
            if st.name.is_empty() || slot.built_in {
                continue;
            }
            if let Some(name) = claim(st) {
                let id = built_in_id(name);
                if taken.insert(id.clone()) {
                    *slot = StyleId { id, name: built_in_display(name), built_in: true };
                }
            }
        }
    }
    for (istd, (st, slot)) in raw.iter().zip(&mut ids).enumerate() {
        let name = st.name.trim();
        if name.is_empty() || slot.built_in {
            continue;
        }
        let free = [name.to_string(), format!("{name} ({istd})"), format!("{name} (style {istd})")].into_iter().find(|id| !taken.contains(id));
        let id = free.unwrap_or_default();
        taken.insert(id.clone());
        *slot = StyleId { id, name: name.to_string(), built_in: false };
    }
    ids
}

/// The id and the name of each style called so in a file that gives only names (RTF), and whether
/// it is one of Word's own.
pub fn named(names: &[&str]) -> Vec<(String, String, bool)> {
    let raw: Vec<RawStyle> = names.iter().map(|n| RawStyle { sti: NO_STI, name: (*n).to_string(), ..Default::default() }).collect();
    style_ids(&raw).into_iter().map(|s| (s.id, s.name, s.built_in)).collect()
}

/// The `sti` of a style that is none of Word's own.
const NO_STI: u16 = 0x0FFE;

/// Only the ids of [`style_ids`].
pub(crate) fn ids(raw: &[RawStyle]) -> Vec<String> {
    style_ids(raw).into_iter().map(|s| s.id).collect()
}

/// The id Word gives its own style `name` in a `.docx`.
fn built_in_id(name: &str) -> String {
    match name {
        "annotation text" => return "CommentText".into(),
        "annotation reference" => return "CommentReference".into(),
        "annotation subject" => return "CommentSubject".into(),
        "macro" => return "MacroText".into(),
        "Normal Table" => return "TableNormal".into(),
        "Normal (Web)" => return "NormalWeb".into(),
        "HTML Top of Form" => return "z-TopofForm".into(),
        "HTML Bottom of Form" => return "z-BottomofForm".into(),
        "Outline List 1" => return "1ai".into(),
        "Outline List 2" => return "111111".into(),
        "Outline List 3" => return "ArticleSection".into(),
        _ => {}
    }
    let words = |s: &str| capitalised(s).replace(' ', "");
    match name.split_once(" Accent ") {
        Some((table, n)) => format!("{}-Accent{n}", words(table)),
        None => words(name),
    }
}

/// The name shown for Word's own style `name`, which the file keeps in lower case for some.
fn built_in_display(name: &str) -> String {
    if name.starts_with(|c: char| c.is_ascii_lowercase()) { capitalised(name) } else { name.to_string() }
}

/// Each word with a capital, but for "of"; "toc" and "toa" are initials.
fn capitalised(name: &str) -> String {
    let word = |w: &str| match w {
        "of" | "effects" => w.to_string(),
        "toc" | "toa" => w.to_ascii_uppercase(),
        _ => {
            let mut c = w.chars();
            c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
        }
    };
    name.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(sti: u16, name: &str) -> RawStyle {
        RawStyle { sti, name: name.into(), ..Default::default() }
    }

    #[test]
    fn words_own_styles_take_the_ids_of_a_docx() {
        let of = |name: &str| {
            let id = style_ids(&[raw(0x0FFE, name)]).remove(0);
            assert!(id.built_in, "{name}");
            (id.id, id.name)
        };
        for (name, id, shown) in [
            ("heading 1", "Heading1", "Heading 1"),
            ("toc 3", "TOC3", "TOC 3"),
            ("TOC Heading", "TOCHeading", "TOC Heading"),
            ("table of figures", "TableofFigures", "Table of Figures"),
            ("annotation text", "CommentText", "Annotation Text"),
            ("Normal Table", "TableNormal", "Normal Table"),
            ("Default Paragraph Font", "DefaultParagraphFont", "Default Paragraph Font"),
            ("Normal (Web)", "NormalWeb", "Normal (Web)"),
            ("Light List Accent 2", "LightList-Accent2", "Light List Accent 2"),
        ] {
            assert_eq!(of(name), (id.to_string(), shown.to_string()));
        }
    }

    /// The author's styles keep their names, also where they look like Word's or like each other.
    #[test]
    fn an_authors_style_keeps_its_name_and_never_shares_an_id() {
        let ids = style_ids(&[raw(0x0FFE, "Body text"), raw(66, "Body Text"), raw(0x0FFE, "my style"), raw(0x0FFE, "my style"), raw(0x0FFE, "Heading1"), raw(1, "heading 1"), raw(0x0FFE, "")]);
        let names: Vec<_> = ids.iter().map(|i| (i.name.as_str(), i.built_in)).collect();
        assert_eq!(
            names,
            [("Body text", false), ("Body Text", true), ("my style", false), ("my style", false), ("Heading1", false), ("Heading 1", true), ("", false)]
        );
        assert_eq!(ids[5].id, "Heading1");
        let mut all: Vec<_> = ids.iter().map(|i| i.id.as_str()).collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), ids.len());
    }
}
