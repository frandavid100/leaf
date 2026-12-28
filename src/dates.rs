//! Today's date and time as text, in the forms people write in the document's language.
use wordcraft_engine::Session;

/// A local moment. `weekday` goes from 1, Monday, to 7, Sunday.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
}

const MONTHS_ES: [&str; 12] = [
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
];
const DAYS_ES: [&str; 7] = [
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
    "domingo",
];
const MONTHS_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS_EN: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// The language of the text at the caret, or the document's.
pub fn language(session: &Session) -> String {
    match crate::proofing_defaults::effective_choice(session) {
        choice if ["off", "mixed", "default"].contains(&choice.as_str()) => {
            crate::proofing_defaults::language(session)
        }
        language => language,
    }
}

/// The forms to choose from, longest first. Names of months are only written in Spanish and
/// English; other languages get the forms with numbers.
pub fn forms(language: &str, now: Moment) -> Vec<String> {
    let Moment {
        year,
        month,
        day,
        hour,
        minute,
        ..
    } = now;
    let tag = language.to_ascii_lowercase();
    let (month_name, day_name) = (now.month as usize - 1, now.weekday as usize - 1);
    let iso = format!("{year}-{month:02}-{day:02}");
    let clock = format!("{hour:02}:{minute:02}");
    let numbers = format!("{day:02}/{month:02}/{year}");
    if tag.starts_with("es") {
        let date = format!("{day} de {} de {year}", MONTHS_ES[month_name]);
        vec![
            format!("{}, {date}", DAYS_ES[day_name]),
            date,
            numbers.clone(),
            iso,
            clock.clone(),
            format!("{numbers} {clock}"),
        ]
    } else if tag == "en-us" || tag == "en" {
        let date = format!("{} {day}, {year}", MONTHS_EN[month_name]);
        let numbers = format!("{month}/{day}/{year}");
        let (hour, half) = (hour, if hour < 12 { "AM" } else { "PM" });
        let hour = if hour % 12 == 0 { 12 } else { hour % 12 };
        let clock = format!("{hour}:{minute:02} {half}");
        vec![
            format!("{}, {date}", DAYS_EN[day_name]),
            date,
            numbers.clone(),
            iso,
            clock.clone(),
            format!("{numbers} {clock}"),
        ]
    } else if tag.starts_with("en") {
        let date = format!("{day} {} {year}", MONTHS_EN[month_name]);
        vec![
            format!("{}, {date}", DAYS_EN[day_name]),
            date,
            numbers.clone(),
            iso,
            clock.clone(),
            format!("{numbers} {clock}"),
        ]
    } else {
        let numbers = if tag.starts_with("de") {
            format!("{day:02}.{month:02}.{year}")
        } else {
            numbers
        };
        vec![
            numbers.clone(),
            iso,
            clock.clone(),
            format!("{numbers} {clock}"),
        ]
    }
}
