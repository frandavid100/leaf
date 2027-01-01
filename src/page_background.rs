//! Page color, page border, watermark and drop caps.
use serde_json::json;
use wordcraft_doc::{
    SectionProps,
    props::{Border, BorderStyle, Borders, Rgb},
};
use wordcraft_engine::Session;

/// Points from the edge of the paper, as Word puts a new page border.
const BORDER_SPACE: f32 = 24.;

/// The line around the pages.
#[derive(Clone, Debug, PartialEq)]
pub struct PageBorder {
    /// As Word names it: "single", "double"…
    pub style: String,
    /// RRGGBB, or `None` for the automatic color.
    pub color: Option<String>,
    /// Points.
    pub width: f32,
}

impl Default for PageBorder {
    /// Word's own new border.
    fn default() -> Self {
        Self {
            style: "single".into(),
            color: None,
            width: 0.5,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Background {
    /// RRGGBB, or `None` for plain paper.
    pub color: Option<String>,
    /// What the first section with a border has; `None` when no page has one.
    pub border: Option<PageBorder>,
    /// Empty for no watermark.
    pub watermark: String,
    pub diagonal: bool,
}

fn sides(borders: &mut Borders) -> [&mut Option<Border>; 4] {
    [
        &mut borders.top,
        &mut borders.left,
        &mut borders.bottom,
        &mut borders.right,
    ]
}

fn section_border(section: &SectionProps) -> Option<PageBorder> {
    let mut borders = section.page_borders?;
    sides(&mut borders)
        .into_iter()
        .flatten()
        .find(|side| side.is_visible())
        .map(|side| PageBorder {
            style: side.style.ooxml().into(),
            color: side.color.map(|color| color.hex()),
            width: side.width,
        })
}

/// Put what differs between `old` and `new` on the sides that have a line, so that a border
/// only on some pages, sides or sections stays there. Without an old one every page gets it.
fn set_border(s: &mut Session, old: Option<&PageBorder>, new: Option<&PageBorder>) {
    let ends: Vec<usize> = s.doc.sections().iter().map(|(end, _)| *end).collect();
    let color = |b: &PageBorder| b.color.as_deref().and_then(Rgb::parse);
    for end in ends {
        let section = s.doc.section_mut(end);
        match (old, new) {
            (_, None) => {
                section.page_borders = None;
                section.page_border_place = Default::default();
            }
            (None, Some(new)) => {
                section.page_borders = Some(Borders::box_(Border {
                    style: BorderStyle::from_ooxml(&new.style),
                    width: new.width,
                    color: color(new),
                    space: BORDER_SPACE,
                }));
                section.page_border_place = Default::default();
            }
            (Some(old), Some(new)) => {
                let Some(borders) = &mut section.page_borders else {
                    continue;
                };
                for side in sides(borders).into_iter().flatten() {
                    if !side.is_visible() {
                        continue;
                    }
                    if new.style != old.style {
                        side.style = BorderStyle::from_ooxml(&new.style);
                    }
                    if new.color != old.color {
                        side.color = color(new);
                    }
                    if new.width != old.width {
                        side.width = new.width;
                    }
                }
            }
        }
    }
}

pub fn current(s: &Session) -> Background {
    let settings = &s.doc.settings;
    Background {
        color: settings.page_color.map(|color| color.hex()),
        border: s
            .doc
            .sections()
            .into_iter()
            .find_map(|(_, section)| section_border(section)),
        watermark: settings
            .watermark
            .as_ref()
            .map(|w| w.text.clone())
            .unwrap_or_default(),
        diagonal: settings.watermark.as_ref().is_none_or(|w| w.diagonal),
    }
}

/// Apply what changed, in one undo step. Returns whether anything did.
pub fn apply(s: &mut Session, new: &Background) -> Result<bool, String> {
    let old = current(s);
    let new = Background {
        watermark: new.watermark.trim().to_owned(),
        ..new.clone()
    };
    let color = new.color != old.color;
    let border = new.border != old.border;
    let watermark = new.watermark != old.watermark
        || (!new.watermark.is_empty() && new.diagonal != old.diagonal);
    if !color && !border && !watermark {
        return Ok(false);
    }
    crate::operations::atomic(s, crate::t!("Page Background"), |s| {
        if color {
            s.run("design.pageColor", &json!({"color": new.color}))
                .map_err(|e| e.to_string())?;
        }
        if border {
            set_border(s, old.border.as_ref(), new.border.as_ref());
        }
        if watermark {
            let options = if new.watermark.is_empty() {
                json!({"remove": true})
            } else {
                json!({"text": new.watermark, "diagonal": new.diagonal})
            };
            s.run("design.watermark", &options)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    })?;
    Ok(true)
}

/// `position` is "none", "dropped" or "margin".
pub fn drop_cap(s: &mut Session, position: &str) -> Result<(), String> {
    let options = json!({"position": position, "keep": true});
    s.run("insert.dropCap", &options)
        .map(|_| ())
        .map_err(|error| {
            let text = error.to_string();
            if text.contains("table") {
                crate::t!("Drop caps cannot be used in a table.").into()
            } else if text.contains("empty") || text.contains("space") {
                crate::t!("The paragraph must start with a letter.").into()
            } else {
                text
            }
        })
}
