//! Page color, watermark and drop caps.
use serde_json::json;
use wordcraft_engine::Session;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Background {
    /// RRGGBB, or `None` for plain paper.
    pub color: Option<String>,
    /// Empty for no watermark.
    pub watermark: String,
    pub diagonal: bool,
}

pub fn current(s: &Session) -> Background {
    let settings = &s.doc.settings;
    Background {
        color: settings.page_color.map(|color| color.hex()),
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
    let watermark = new.watermark != old.watermark
        || (!new.watermark.is_empty() && new.diagonal != old.diagonal);
    if !color && !watermark {
        return Ok(false);
    }
    crate::operations::atomic(s, crate::t!("Page Background"), |s| {
        if color {
            s.run("design.pageColor", &json!({"color": new.color}))
                .map_err(|e| e.to_string())?;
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
