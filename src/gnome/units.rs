//! Lengths are written in centimetres, or in inches where people use them. Fonts, lines
//! and the space between paragraphs stay in points, as in other word processors.
use super::*;

fn inches() -> bool {
    thread_local! {
        static INCHES: bool = wordcraft_gnome::regional_defaults::inches();
    }
    INCHES.with(|inches| *inches)
}
/// How many points the unit has.
pub(super) fn points() -> f64 {
    if inches() { 72. } else { 72. / 2.54 }
}
pub(super) fn name() -> &'static str {
    if inches() {
        wordcraft_gnome::t!("in")
    } else {
        wordcraft_gnome::t!("cm")
    }
}
/// The title of a measure, with its unit.
pub(super) fn label(title: &str) -> String {
    format!("{title} ({})", name())
}
/// The marks of the ruler between two numbers.
pub(super) fn ruler_steps() -> i32 {
    if inches() { 8 } else { 2 }
}
/// A field for a length, whose value is in the unit that people see.
pub(super) fn input(value: f64, min: f64, max: f64) -> gtk::SpinButton {
    let n = gtk::SpinButton::with_range(min, max, 0.1);
    n.set_digits(2);
    n.set_value(value);
    n.set_width_chars(7);
    n.set_valign(gtk::Align::Center);
    n
}
