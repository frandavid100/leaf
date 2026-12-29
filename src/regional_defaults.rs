//! The language and paper of new documents, from the regional settings of the computer.
//!
//! Without a usable region both keep the values WordCraft starts with.

/// Places where Letter, not A4, is the everyday paper (Unicode CLDR `paperSize`).
const LETTER: [&str; 14] = [
    "BZ", "CA", "CL", "CO", "CR", "GT", "MX", "NI", "PA", "PH", "PR", "SV", "US", "VE",
];
/// Points, like every page size in WordCraft.
const A4: (f32, f32) = (595.3, 841.9);

type Lookup<'a> = &'a dyn Fn(&str) -> Option<String>;

fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// `es_ES.UTF-8@euro` is Spanish in Spain. The C and POSIX locales are not a language.
fn parse(locale: &str) -> Option<(String, Option<String>)> {
    let locale = locale.split(['.', '@']).next()?;
    let mut parts = locale.split(['_', '-']);
    let language = parts.next()?.to_lowercase();
    if !(2..=3).contains(&language.len()) || !language.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let region = parts
        .find(|part| part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic()))
        .map(str::to_uppercase);
    Some((language, region))
}

fn usual_region(language: &str) -> Option<&'static str> {
    Some(match language {
        "en" => "US",
        "es" | "ca" | "eu" | "gl" => "ES",
        "fr" => "FR",
        "de" => "DE",
        "it" => "IT",
        "pt" => "BR",
        "pl" => "PL",
        "ru" => "RU",
        _ => return None,
    })
}

fn language_from(get: Lookup) -> Option<String> {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| get(name))
        .and_then(|value| parse(&value));
    // Like gettext, the list of preferred languages comes first.
    let preferred = get("LANGUAGE").and_then(|list| list.split(':').find_map(parse));
    let (language, region) = preferred.or_else(|| locale.clone())?;
    let region = region
        .or_else(|| locale.filter(|(other, _)| *other == language)?.1)
        .or_else(|| usual_region(&language).map(str::to_owned));
    let tag = region.map_or(language.clone(), |region| format!("{language}-{region}"));
    wordcraft_engine::proof::lang::normalize_tag(&tag)
}

fn paper_from(get: Lookup) -> Option<(f32, f32)> {
    let value = ["LC_ALL", "LC_PAPER", "LANG"]
        .iter()
        .find_map(|name| get(name))?;
    let region = parse(&value)?.1?;
    (!LETTER.contains(&region.as_str())).then_some(A4)
}

pub fn language() -> Option<String> {
    language_from(&variable)
}

/// The page of new documents when it is not WordCraft's Letter.
pub fn paper() -> Option<(f32, f32)> {
    paper_from(&variable)
}

/// Whether people measure in inches there.
pub fn inches() -> bool {
    inches_from(&variable)
}

fn inches_from(get: Lookup) -> bool {
    ["LC_ALL", "LC_MEASUREMENT", "LANG"]
        .iter()
        .find_map(|name| get(name))
        .and_then(|value| parse(&value)?.1)
        .is_some_and(|region| matches!(region.as_str(), "US" | "LR" | "MM" | "PR"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with<T>(values: &[(&str, &str)], read: fn(Lookup) -> T) -> T {
        read(&|name| {
            let found = values.iter().find(|(key, _)| *key == name);
            found.map(|(_, value)| value.to_string())
        })
    }

    #[test]
    fn the_language_follows_the_computer_with_its_region() {
        let language = |values: &[(&str, &str)]| with(values, language_from);
        assert_eq!(language(&[]), None);
        assert_eq!(language(&[("LANG", "C.UTF-8")]), None);
        assert_eq!(language(&[("LANG", "POSIX")]), None);
        for (locale, tag) in [
            ("es_ES.UTF-8", "es-ES"),
            ("es_MX.UTF-8", "es-MX"),
            ("en_GB.UTF-8", "en-GB"),
            ("ca_ES@valencia", "ca-ES"),
            ("es", "es-ES"),
            ("en", "en-US"),
        ] {
            assert_eq!(language(&[("LANG", locale)]).as_deref(), Some(tag));
        }
        let listed = [("LANGUAGE", "es:en"), ("LANG", "en_US.UTF-8")];
        assert_eq!(language(&listed).as_deref(), Some("es-ES"));
        let region = [("LANGUAGE", "es"), ("LANG", "es_AR.UTF-8")];
        assert_eq!(language(&region).as_deref(), Some("es-AR"));
        let messages = [("LC_MESSAGES", "fr_FR.UTF-8"), ("LANG", "en_US.UTF-8")];
        assert_eq!(language(&messages).as_deref(), Some("fr-FR"));
    }

    #[test]
    fn the_paper_follows_the_region_and_not_the_language() {
        let paper = |values: &[(&str, &str)]| with(values, paper_from);
        assert_eq!(paper(&[]), None);
        assert_eq!(paper(&[("LANG", "C.UTF-8")]), None);
        assert_eq!(paper(&[("LANG", "en_US.UTF-8")]), None);
        assert_eq!(paper(&[("LANG", "es_MX.UTF-8")]), None);
        assert_eq!(paper(&[("LANG", "es_ES.UTF-8")]), Some(A4));
        // Leaf in English on a computer with Spanish formats.
        let mixed = [("LANG", "en_US.UTF-8"), ("LC_PAPER", "es_ES.UTF-8")];
        assert_eq!(paper(&mixed), Some(A4));
    }

    #[test]
    fn only_some_regions_measure_in_inches() {
        let inches = |values: &[(&str, &str)]| with(values, inches_from);
        assert!(!inches(&[]) && !inches(&[("LANG", "C.UTF-8")]));
        assert!(!inches(&[("LANG", "es_ES.UTF-8")]) && !inches(&[("LANG", "en_CA.UTF-8")]));
        assert!(inches(&[("LANG", "en_US.UTF-8")]));
        assert!(!inches(&[
            ("LANG", "en_US.UTF-8"),
            ("LC_MEASUREMENT", "es_ES.UTF-8")
        ]));
    }
}
