//! Inspect and traverse WordCraft history, and remember a replayable formatting result.
use serde_json::{Value, json};
use wordcraft_engine::Session;

/// Redo has a public top-label API, but no enumeration API. Inspect a disposable
/// session restored from the engine's own edit snapshot; never touch the live one.
pub fn labels(s: &Session, redo: bool) -> Vec<String> {
    if !redo {
        return s.undo_labels();
    }
    if !s.can_redo() {
        return Vec::new();
    }
    let mut copy = Session::new(wordcraft_doc::Document::new());
    copy.restore(s.edit_snapshot());
    let mut result = Vec::new();
    while let Some(label) = copy.redo_label() {
        result.push(label.to_string());
        if copy.run("edit.redo", &json!({})).is_err() {
            break;
        }
    }
    result
}
pub fn travel(s: &mut Session, redo: bool, count: usize) -> Result<usize, String> {
    let mut done = 0;
    while done < count && if redo { s.can_redo() } else { s.can_undo() } {
        if let Err(e) = s.run(if redo { "edit.redo" } else { "edit.undo" }, &json!({})) {
            return if done == 0 {
                Err(e.to_string())
            } else {
                Ok(done)
            };
        }
        done += 1;
    }
    Ok(done)
}

#[derive(Clone, Debug, PartialEq)]
pub struct RepeatAction {
    document: u64,
    command: String,
    params: Value,
}
impl RepeatAction {
    /// Deliberately supports scalar character/paragraph formatting, symbols and dates. No
    /// selection IDs, clipboard content, IO or structural commands are replayed.
    pub fn capture(s: &Session) -> Option<Self> {
        let (id, args) = s.last_command.as_ref()?;
        let toggle = match id.as_str() {
            "format.bold" => Some("bold"),
            "format.italic" => Some("italic"),
            "format.underline" => Some("underline"),
            "format.strike" | "format.strikethrough" => Some("strike"),
            "format.superscript" | "format.subscript" => Some("vertAlign"),
            "format.smallCaps" => Some("smallCaps"),
            "format.allCaps" => Some("caps"),
            "format.hidden" => Some("hidden"),
            "format.outline" => Some("outline"),
            "format.shadow" => Some("shadow"),
            "format.emboss" => Some("emboss"),
            "format.engrave" => Some("engrave"),
            _ => None,
        };
        let (command, params) = if let Some(key) = toggle {
            let props = crate::text_properties::selected_resolved(s);
            let first = serde_json::to_value(props.first()?).ok()?;
            let value = first.get(key)?.clone();
            if !props.iter().all(|p| {
                serde_json::to_value(p)
                    .ok()
                    .is_some_and(|v| v[key] == value)
            }) {
                return None;
            }
            if key == "underline" {
                // The line and the spaces it skips are two properties set by one command.
                let words = first.get("underlineWords")?.clone();
                if !props.iter().all(|p| words == p.underline_words) {
                    return None;
                }
                (
                    id.clone(),
                    json!({"value":value != "none", "style":value, "words":words}),
                )
            } else {
                ("format.set".into(), json!({"props":{key:value}}))
            }
        } else {
            let allowed = match id.as_str() {
                "format.set" => vec!["props"],
                "format.changeCase" => vec!["mode"],
                "insert.symbol" => vec!["char"],
                "insert.dateTime" => vec!["format"],
                "para.heading1" | "para.heading2" | "para.heading3" | "para.normal" => vec![],
                "format.clear" | "format.resetChar" | "format.growFont" | "format.shrinkFont" => {
                    vec![]
                }
                "para.align" => vec!["value"],
                "para.keepNext"
                | "para.keepLines"
                | "para.pageBreakBefore"
                | "para.widowControl"
                | "para.ltr"
                | "para.rtl" => vec!["value"],
                "leaf.proofText" => vec!["choice"],
                "format.font" => vec!["name"],
                "format.size" => vec!["size"],
                "format.color" | "format.highlight" | "leaf.highlight" => vec!["color"],
                "para.spacing" => vec!["before", "after"],
                "para.indents" => vec!["left", "right", "firstLine"],
                "para.lineSpacing" => vec!["value", "exactly", "atLeast"],
                "para.alignLeft" | "para.alignCenter" | "para.alignRight" | "para.justify"
                | "para.indent" | "para.outdent" => vec![],
                "para.style" => vec!["style"],
                _ => return None,
            };
            let source = args.as_object()?;
            if source.keys().any(|k| !allowed.contains(&k.as_str())) {
                return None;
            }
            if id == "format.set" {
                let props = args["props"].as_object()?;
                if props.is_empty()
                    || props.keys().any(|k| {
                        !matches!(
                            k.as_str(),
                            "bold"
                                | "italic"
                                | "underline"
                                | "strike"
                                | "size"
                                | "font"
                                | "color"
                                | "highlight"
                                | "superscript"
                                | "subscript"
                                | "spacing"
                                | "scale"
                                | "position"
                                | "caps"
                                | "small_caps"
                                | "smallCaps"
                                | "vertAlign"
                                | "doubleStrike"
                                | "hidden"
                                | "outline"
                                | "shadow"
                                | "emboss"
                                | "engrave"
                                | "underlineColor"
                        )
                    })
                {
                    return None;
                }
            }
            (id.clone(), args.clone())
        };
        Some(Self {
            document: s.document_id(),
            command,
            params,
        })
    }
    pub fn applies_to(&self, s: &Session) -> bool {
        self.document == s.document_id()
    }
    pub fn apply(&self, s: &mut Session) -> Result<bool, String> {
        if !self.applies_to(s) {
            return Err(
                wordcraft_gnome::t!("The document has changed; open this dialog again.").into(),
            );
        }
        if crate::text_properties::formatting_matches(s, &self.command, &self.params) {
            return Ok(false);
        }
        let rev = s.rev();
        let typing = s.typing_props();
        s.run(&self.command, &self.params)
            .map_err(|e| e.to_string())?;
        Ok(s.rev() != rev || s.typing_props() != typing)
    }
}

#[derive(Clone, Debug)]
pub struct RepeatRecipe {
    actions: Vec<RepeatAction>,
}
impl RepeatRecipe {
    pub fn description(&self) -> String {
        if self.actions.len() == 1 {
            self.actions[0].description()
        } else {
            crate::i18n::interpolate(
                crate::t!("Repeat {count} actions"),
                &[("count", self.actions.len().to_string())],
            )
        }
    }
    pub fn len(&self) -> usize {
        self.actions.len()
    }
}
impl RepeatAction {
    fn description(&self) -> String {
        let name = if self.command == "format.set" {
            let p = &self.params["props"];
            if p.get("bold").is_some() {
                crate::t!("Bold")
            } else if p.get("italic").is_some() {
                crate::t!("Italic")
            } else if p.get("underline").is_some() {
                crate::t!("Underline")
            } else if p.get("vertAlign").is_some() {
                crate::t!("Text Position")
            } else if p.get("size").is_some() {
                crate::t!("Font Size")
            } else {
                crate::t!("Text Formatting")
            }
        } else {
            match self.command.as_str() {
                "format.underline" => crate::t!("Underline"),
                "format.font" => crate::t!("Font"),
                "format.size" => crate::t!("Font Size"),
                "format.color" => crate::t!("Text Color"),
                "format.highlight" | "leaf.highlight" => crate::t!("Highlight"),
                "format.changeCase" => crate::t!("Change Case"),
                "format.clear" => crate::t!("Clear Text Formatting"),
                "leaf.proofText" => crate::t!("Language"),
                _ => crate::t!("Paragraph Formatting"),
            }
        };
        name.into()
    }
}
/// A bounded log of explicit public-command intents, never engine undo records.
/// A repeated range is flattened and replaces that range with one recipe. Thus
/// its first menu row and body agree, and repeating cannot recursively grow it.
#[derive(Default)]
pub struct RepeatHistory {
    document: Option<u64>,
    generation: u64,
    recipes: Vec<RepeatRecipe>,
}
impl RepeatHistory {
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn available(&self, s: &Session) -> bool {
        self.document == Some(s.document_id())
            && !self.recipes.is_empty()
            && !wordcraft_engine::cmd::protect::enforced(&s.doc)
    }
    pub fn record(&mut self, s: &Session) {
        if self.document != Some(s.document_id()) {
            self.document = Some(s.document_id());
            self.recipes.clear();
            self.generation = self.generation.wrapping_add(1);
        }
        let Some(action) = RepeatAction::capture(s) else {
            return;
        };
        if self
            .recipes
            .last()
            .is_some_and(|r| r.actions == [action.clone()])
        {
            return;
        }
        self.recipes.push(RepeatRecipe {
            actions: vec![action],
        });
        if self.recipes.len() > 50 {
            self.recipes.remove(0);
        }
        self.generation = self.generation.wrapping_add(1);
    }
    pub fn descriptions(&self) -> Vec<String> {
        self.recipes
            .iter()
            .enumerate()
            .rev()
            .map(|(index, _)| {
                let selected = &self.recipes[index..];
                let labels = selected
                    .iter()
                    .map(RepeatRecipe::description)
                    .collect::<Vec<_>>()
                    .join(" → ");
                if selected.len() == 1 {
                    labels
                } else {
                    crate::i18n::interpolate(
                        crate::t!("{action} ({count} steps)"),
                        &[("action", labels), ("count", selected.len().to_string())],
                    )
                }
            })
            .collect()
    }
    pub fn repeat_recent(&mut self, s: &mut Session, count: usize) -> Result<bool, String> {
        if !self.available(s) || count == 0 || count > self.recipes.len() {
            return Err(crate::t!("The document has changed; open this dialog again.").into());
        }
        let first = self.recipes.len() - count;
        let actions = self.recipes[first..]
            .iter()
            .flat_map(|r| r.actions.clone())
            .collect::<Vec<_>>();
        let snapshot = s.edit_snapshot();
        let result = crate::operations::atomic(s, crate::t!("Repeat Last Action"), |s| {
            let mut changed = false;
            for action in &actions {
                changed |= action.apply(s)?;
            }
            Ok(changed)
        });
        match result {
            Ok(false) => {
                s.restore(snapshot);
                Ok(false)
            }
            Ok(true) => {
                if count > 1 {
                    self.recipes.truncate(first);
                    self.recipes.push(RepeatRecipe { actions });
                    self.generation = self.generation.wrapping_add(1);
                }
                Ok(true)
            }
            Err(error) => Err(error),
        }
    }
}

pub fn description(label: &str) -> String {
    // Labels remain the engine's actual grouped steps; this is presentation only.
    let localized = match label {
        "Typing" => wordcraft_gnome::t!("Typing"),
        "Set Formatting" | "Character Formatting" | "Format" => {
            wordcraft_gnome::t!("Text Formatting")
        }
        "Paste Text" => wordcraft_gnome::t!("Paste"),
        "Paragraph Spacing" => wordcraft_gnome::t!("Paragraph Spacing"),
        "Line Spacing" => wordcraft_gnome::t!("Line Spacing"),
        "New Paragraph" => wordcraft_gnome::t!("New Paragraph"),
        "Delete Backward" => wordcraft_gnome::t!("Delete"),
        "Alignment" => wordcraft_gnome::t!("Alignment"),
        // Engine descriptions used by Leaf commands remain literal gettext keys.
        "All Caps" => wordcraft_gnome::t!("All Caps"),
        "Apply Style" => wordcraft_gnome::t!("Apply Style"),
        "AutoFit" => wordcraft_gnome::t!("AutoFit"),
        "AutoFit Column by Double-Clicking" => {
            wordcraft_gnome::t!("AutoFit Column by Double-Clicking")
        }
        "Backspace" => wordcraft_gnome::t!("Backspace"),
        "Bookmark" => wordcraft_gnome::t!("Bookmark"),
        "Change List Level" => wordcraft_gnome::t!("Change List Level"),
        "Character Border" => wordcraft_gnome::t!("Character Border"),
        "Clear All Formatting" => wordcraft_gnome::t!("Clear All Formatting"),
        "Close Header and Footer" => wordcraft_gnome::t!("Close Header and Footer"),
        "Create a Style" => wordcraft_gnome::t!("Create a Style"),
        "Decrease Font Size" => wordcraft_gnome::t!("Decrease Font Size"),
        "Delete Columns" => wordcraft_gnome::t!("Delete Columns"),
        "Delete Rows" => wordcraft_gnome::t!("Delete Rows"),
        "Different Odd & Even Pages" => wordcraft_gnome::t!("Different Odd & Even Pages"),
        "Distribute Columns" => wordcraft_gnome::t!("Distribute Columns"),
        "Distribute Rows" => wordcraft_gnome::t!("Distribute Rows"),
        "Double Strikethrough" => wordcraft_gnome::t!("Double Strikethrough"),
        "Edit Footer" => wordcraft_gnome::t!("Edit Footer"),
        "Edit Header" => wordcraft_gnome::t!("Edit Header"),
        "Emboss" => wordcraft_gnome::t!("Emboss"),
        "Enclose Characters" => wordcraft_gnome::t!("Enclose Characters"),
        "Engrave" => wordcraft_gnome::t!("Engrave"),
        "Field" => wordcraft_gnome::t!("Field"),
        "Font Color" => wordcraft_gnome::t!("Font Color"),
        "Formatting at Selection" => wordcraft_gnome::t!("Formatting at Selection"),
        "Hidden" => wordcraft_gnome::t!("Hidden"),
        "Increase Font Size" => wordcraft_gnome::t!("Increase Font Size"),
        "Indents" => wordcraft_gnome::t!("Indents"),
        "Insert Above" => wordcraft_gnome::t!("Insert Above"),
        "Insert Below" => wordcraft_gnome::t!("Insert Below"),
        "Insert Left" => wordcraft_gnome::t!("Insert Left"),
        "Insert Right" => wordcraft_gnome::t!("Insert Right"),
        "Insert Row or Column by Clicking" => {
            wordcraft_gnome::t!("Insert Row or Column by Clicking")
        }
        "Left-to-Right Text Direction" => wordcraft_gnome::t!("Left-to-Right Text Direction"),
        "Line Break" => wordcraft_gnome::t!("Line Break"),
        "Line and Paragraph Spacing" => wordcraft_gnome::t!("Line and Paragraph Spacing"),
        "Modify Style" => wordcraft_gnome::t!("Modify Style"),
        "Move Paragraph Down" => wordcraft_gnome::t!("Move Paragraph Down"),
        "Move Paragraph Up" => wordcraft_gnome::t!("Move Paragraph Up"),
        "Move Table by Dragging" => wordcraft_gnome::t!("Move Table by Dragging"),
        "New Comment" => wordcraft_gnome::t!("New Comment"),
        "Symbol" => wordcraft_gnome::t!("Symbol"),
        "Date & Time" => wordcraft_gnome::t!("Date and Time"),
        "Nonbreaking Space" => wordcraft_gnome::t!("Nonbreaking Space"),
        "Normal Style" => wordcraft_gnome::t!("Normal Style"),
        "Page Setup" => wordcraft_gnome::t!("Page Setup"),
        "Pictures" => wordcraft_gnome::t!("Pictures"),
        "Properties" => wordcraft_gnome::t!("Properties"),
        "Repeat Header Rows" => wordcraft_gnome::t!("Repeat Header Rows"),
        "Resize Table by Dragging" => wordcraft_gnome::t!("Resize Table by Dragging"),
        "Resolve" => wordcraft_gnome::t!("Resolve"),
        "Restart at 1" => wordcraft_gnome::t!("Restart at 1"),
        "Reviewing Pane" => wordcraft_gnome::t!("Reviewing Pane"),
        "Right-to-Left Text Direction" => wordcraft_gnome::t!("Right-to-Left Text Direction"),
        "Select Table Cells by Clicking" => wordcraft_gnome::t!("Select Table Cells by Clicking"),
        "Set Character Formatting" => wordcraft_gnome::t!("Set Character Formatting"),
        "Shift+Tab" => wordcraft_gnome::t!("Shift+Tab"),
        "Sort" => wordcraft_gnome::t!("Sort"),
        "Spelling Suggestions" => wordcraft_gnome::t!("Spelling Suggestions"),
        "Tab" => wordcraft_gnome::t!("Tab"),
        "Tab Character" => wordcraft_gnome::t!("Tab Character"),
        "Table Column Width" => wordcraft_gnome::t!("Table Column Width"),
        "Table Row Height" => wordcraft_gnome::t!("Table Row Height"),
        "Tabs" => wordcraft_gnome::t!("Tabs"),
        "Text Highlight Color" => wordcraft_gnome::t!("Text Highlight Color"),
        "Track Changes" => wordcraft_gnome::t!("Track Changes"),
        "Type Text" => wordcraft_gnome::t!("Type Text"),
        "Underline Color" => wordcraft_gnome::t!("Underline Color"),
        "Update Style to Match Selection" => wordcraft_gnome::t!("Update Style to Match Selection"),
        "Widow/Orphan Control" => wordcraft_gnome::t!("Widow/Orphan Control"),
        _ => return crate::i18n::translate(label),
    };
    localized.into()
}
