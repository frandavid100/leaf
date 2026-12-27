//! Explicit list choices use public WordCraft commands; counters remain engine-owned.
use serde_json::{Value, json};
use std::{collections::BTreeSet, sync::Arc};
use wordcraft_doc::{
    StoryRef,
    numbering::{Counters, Level, ListKind, Numbering, levels_for},
    props::NumRef,
    section::NumFormat,
};
use wordcraft_engine::{CmdError, CommandSpec, Registry, Session};
/// The designs of the galleries, by WordCraft's names.
pub const KINDS: [&str; 11] = [
    "•",
    "○",
    "▪",
    "–",
    "numbered",
    "numberedParen",
    "upperLetter",
    "lowerLetter",
    "lowerRoman",
    "legal",
    "outline",
];
pub fn matches(s: &Session, kind: &str) -> bool {
    let Some(kind) = ListKind::parse(kind) else {
        return false;
    };
    let want = levels_for(kind);
    let positions = crate::text_properties::paragraph_positions(s);
    !positions.is_empty()
        && positions.iter().all(|pos| {
            s.doc
                .para_at(pos)
                .and_then(|p| s.doc.styles.resolve_para(&p.props).numbering)
                .filter(|n| n.num != 0)
                .is_some_and(|n| {
                    want.iter().enumerate().all(|(i, w)| {
                        s.doc.numbering.level(n.num, i as u8).is_some_and(|l| {
                            l.format == w.format
                                && l.text == w.text
                                && (l.indent - w.indent).abs() < 0.01
                                && (l.hanging - w.hanging).abs() < 0.01
                        })
                    })
                })
        })
}
pub fn can_apply(s: &Session, kind: &str) -> bool {
    if matches(s, kind) {
        return true;
    }
    let Some(wanted) = ListKind::parse(kind) else {
        return false;
    };
    if wanted.is_bullet() {
        return true;
    }
    let listed = numbered(s);
    listed.iter().all(Option::is_none) || redesignable(s).is_some()
}
/// What a level looks like, without what belongs to its document: where it starts and restarts,
/// and the styles it names.
fn looks(mut level: Level) -> Level {
    let plain = Level::default();
    level.start = plain.start;
    level.restart = plain.restart;
    level.restart_after = plain.restart_after;
    level.style = None;
    level.chr.style = None;
    level
}
fn looks_of(s: &Session, num: u32) -> Option<Vec<Level>> {
    s.doc.numbering.num(num)?;
    let plain = levels_for(ListKind::Numbered);
    Some(
        plain
            .into_iter()
            .enumerate()
            .map(|(i, plain)| {
                looks(
                    s.doc
                        .numbering
                        .level(num, i as u8)
                        .cloned()
                        .unwrap_or(plain),
                )
            })
            .collect(),
    )
}
/// The design every selected paragraph's list has.
fn selected_looks(s: &Session) -> Option<Vec<Level>> {
    let nums = crate::text_properties::paragraph_positions(s)
        .iter()
        .map(|pos| {
            let p = s.doc.para_at(pos)?;
            s.doc.styles.resolve_para(&p.props).numbering
        })
        .map(|n| n.map(|n| n.num).filter(|num| *num != 0))
        .collect::<Option<BTreeSet<_>>>()?;
    let mut all = nums.iter().map(|num| looks_of(s, *num));
    let first = all.next()??;
    all.all(|other| other.as_ref() == Some(&first))
        .then_some(first)
}
/// The design of the selected list when it is none of the galleries'. It names no list, so it
/// can be remembered and used in any document.
pub fn custom(s: &Session) -> Option<Value> {
    if KINDS.iter().any(|kind| matches(s, kind)) {
        return None;
    }
    serde_json::to_value(selected_looks(s)?).ok()
}
fn levels_from(design: &Value) -> Option<Vec<Level>> {
    let levels: Vec<Level> = serde_json::from_value(design.clone()).ok()?;
    (levels.len() == 9).then(|| levels.into_iter().map(looks).collect())
}
fn is_bullet(levels: &[Level]) -> bool {
    levels[0].format == NumFormat::Bullet
}
/// The gallery a custom design belongs in.
pub fn category(design: &Value) -> Option<&'static str> {
    let levels = levels_from(design)?;
    Some(if is_bullet(&levels) {
        "bullets"
    } else if levels[1].text.contains("%1") {
        "multilevel"
    } else {
        "numbering"
    })
}
/// The first three labels of a design, as the document shows them.
pub fn labels(design: &Value) -> Option<Vec<String>> {
    let levels = levels_from(design)?;
    let nested = category(design)? == "multilevel";
    let mut numbering = Numbering::default();
    let num = numbering.try_add_levels(None, levels).ok()?;
    let mut counters = Counters::default();
    (0..3)
        .map(|i| {
            let (label, level) =
                counters.next_label(&numbering, num, if nested { i } else { 0 })?;
            // The symbol fonts' own characters mean nothing in the interface's font.
            let symbol = level.format == NumFormat::Bullet
                && (label
                    .chars()
                    .any(|c| ('\u{e000}'..='\u{f8ff}').contains(&c))
                    || level.chr.font.is_some());
            Some(if symbol { "•".into() } else { label })
        })
        .collect()
}
pub fn can_apply_custom(s: &Session, design: &Value) -> bool {
    levels_from(design).is_some_and(|levels| {
        is_bullet(&levels)
            || numbered(s).iter().all(Option::is_none)
            || redesignable(s).is_some()
            || selected_looks(s).is_some_and(|current| current == levels)
    })
}
/// The numbered (not bulleted) list each selected paragraph is in.
fn numbered(s: &Session) -> Vec<Option<NumRef>> {
    crate::text_properties::paragraph_positions(s)
        .iter()
        .map(|pos| {
            let p = s.doc.para_at(pos)?;
            let n = s.doc.styles.resolve_para(&p.props).numbering?;
            let level = s.doc.numbering.level(n.num, n.level)?;
            (level.format != NumFormat::Bullet).then_some(n)
        })
        .collect()
}
/// The lists to redesign in place: every selected paragraph is numbered, and none takes its
/// number from a style, which would renumber every heading in the document.
fn redesignable(s: &Session) -> Option<BTreeSet<u32>> {
    let positions = crate::text_properties::paragraph_positions(s);
    if positions.is_empty()
        || positions.iter().any(|pos| {
            s.doc
                .para_at(pos)
                .is_none_or(|p| p.props.numbering.is_none())
        })
    {
        return None;
    }
    let nums = numbered(s)
        .into_iter()
        .map(|n| n.map(|n| n.num))
        .collect::<Option<BTreeSet<_>>>()?;
    nums.iter()
        .all(|num| {
            (0..9).all(|i| {
                s.doc
                    .numbering
                    .level(*num, i)
                    .is_none_or(|l| l.style.is_none())
            })
        })
        .then_some(nums)
}
pub fn apply(s: &mut Session, command: &str, args: &Value) -> Result<(), String> {
    if args["off"] == true {
        return s
            .run(
                "para.set",
                &json!({"props":{"numbering":{"num":0,"level":0}}}),
            )
            .map(|_| ())
            .map_err(|e| e.to_string());
    }
    if let Some(design) = args.get("levels") {
        return apply_custom(s, design);
    }
    let kind = args["kind"]
        .as_str()
        .unwrap_or(if command == "para.bullets" {
            "bullet"
        } else if command == "para.multilevel" {
            "legal"
        } else {
            "numbered"
        });
    if matches(s, kind) {
        return Ok(());
    }
    if !can_apply(s, kind) {
        return Err(unavailable());
    }
    if ListKind::parse(kind).is_some_and(|k| !k.is_bullet())
        && let Some(nums) = redesignable(s)
    {
        return redesign(s, levels_for(ListKind::parse(kind).unwrap()), &nums);
    }
    s.run(command, args).map(|_| ()).map_err(|e| e.to_string())
}
fn unavailable() -> String {
    crate::t!("Select only numbered or only unnumbered paragraphs. Numbering that comes from a heading style is changed in Customize List.").into()
}
/// A design of the user's own, by the same rules as the galleries': a numbered list changes in
/// place and other paragraphs get a list, which goes on from the paragraph before when that one
/// has the same design.
fn apply_custom(s: &mut Session, design: &Value) -> Result<(), String> {
    let levels = levels_from(design).ok_or("Invalid list design")?;
    if selected_looks(s).is_some_and(|current| current == levels) {
        return Ok(());
    }
    if !can_apply_custom(s, design) {
        return Err(unavailable());
    }
    if !is_bullet(&levels)
        && let Some(nums) = redesignable(s)
    {
        return redesign(s, levels, &nums);
    }
    register(s, NEW_LIST, new_list);
    s.run(NEW_LIST, &json!({"levels":levels}))
        .map(|_| ())
        .map_err(|e| e.to_string())
}
/// `para.`: with a block of cells selected, WordCraft runs any other command once per cell,
/// which would make a list of each.
const NEW_LIST: &str = "para.leafListDesign";
type Command = fn(&mut Session, &Value) -> wordcraft_engine::CmdResult;
fn register(s: &mut Session, id: &'static str, run: Command) {
    if s.registry.get(id).is_none() {
        let mut specs = s.registry.all().to_vec();
        specs.push(CommandSpec::new(id, "Numbering", "Paragraph", run));
        s.registry = Arc::new(Registry::new(specs));
    }
}
fn new_list(s: &mut Session, args: &Value) -> wordcraft_engine::CmdResult {
    let levels = levels_from(&args["levels"])
        .ok_or_else(|| CmdError::Params("Invalid list design".into()))?;
    let targets = crate::text_properties::paragraph_positions(s);
    let list_of = |s: &Session, pos: &wordcraft_doc::Pos| {
        s.doc
            .para_at(pos)
            .and_then(|p| s.doc.styles.resolve_para(&p.props).numbering)
            .filter(|n| n.num != 0)
    };
    let previous = targets
        .first()
        .and_then(|first| {
            let path = s.doc.prev_para(first.story, &first.path)?;
            s.doc.para(first.story, &path)?.props.numbering
        })
        .filter(|n| n.num != 0 && looks_of(s, n.num).is_some_and(|l| l == levels));
    let num = match previous {
        Some(n) => n.num,
        None => Arc::make_mut(&mut s.doc.numbering).try_add_levels(None, levels)?,
    };
    for pos in targets {
        let level = list_of(s, &pos).map_or(0, |n| n.level);
        let para = s.doc.para_mut(pos.story, &pos.path)?;
        let props = &mut para.props;
        props.numbering = Some(NumRef { num, level });
        // The list's own indents, as WordCraft's list commands do.
        props.indent_left = None;
        props.indent_first = None;
        props.indent_left_chars = None;
        props.indent_first_chars = None;
        if props.style.as_deref().is_none_or(|style| style == "Normal") {
            props.style = Some("ListParagraph".into());
        }
        para.touch();
    }
    Ok(json!({}))
}
/// WordCraft's own command restarts a list when its design changes. Change the levels of the
/// whole list instead, so its numbers, levels and starting values continue (#261).
fn redesign(s: &mut Session, levels: Vec<Level>, nums: &BTreeSet<u32>) -> Result<(), String> {
    register(s, "leaf.listDesign", set_design);
    s.run("leaf.listDesign", &json!({"levels":levels,"nums":nums}))
        .map(|_| ())
        .map_err(|e| e.to_string())
}
/// The new levels belong to each list, not to the definition it can share with other lists.
fn set_design(s: &mut Session, args: &Value) -> wordcraft_engine::CmdResult {
    let invalid = || CmdError::Params("Invalid list design".into());
    let design: Vec<Level> =
        serde_json::from_value(args["levels"].clone()).map_err(|_| invalid())?;
    let nums: BTreeSet<u32> =
        serde_json::from_value(args["nums"].clone()).map_err(|_| invalid())?;
    for id in &nums {
        let levels = design
            .iter()
            .cloned()
            .enumerate()
            .map(|(i, mut level)| {
                if let Some(old) = s.doc.numbering.level(*id, i as u8) {
                    level.start = old.start;
                    level.restart = old.restart;
                    level.restart_after = old.restart_after;
                }
                (i as u8, level)
            })
            .collect();
        let num = Arc::make_mut(&mut s.doc.numbering)
            .nums
            .iter_mut()
            .find(|n| n.id == *id)
            .ok_or_else(invalid)?;
        num.level_overrides = levels;
    }
    // Every item is laid out again, also the ones outside the selection.
    let stories: Vec<StoryRef> = std::iter::once(StoryRef::Body)
        .chain(s.doc.parts.keys().map(|id| StoryRef::Part(*id)))
        .collect();
    for story in stories {
        for path in s.doc.para_paths(story) {
            let listed = s
                .doc
                .para(story, &path)
                .and_then(|p| p.props.numbering)
                .is_some_and(|n| nums.contains(&n.num));
            if listed {
                s.doc.para_mut(story, &path)?.touch();
            }
        }
    }
    Ok(json!({}))
}
pub fn previous_compatible(s: &Session) -> Option<NumRef> {
    let at = s.sel.ordered().0;
    let current = s
        .doc
        .para_at(&at)
        .and_then(|p| s.doc.styles.resolve_para(&p.props).numbering)
        .filter(|n| n.num != 0)?;
    for path in s
        .doc
        .para_paths(at.story)
        .into_iter()
        .rev()
        .filter(|p| p < &at.path && p.parent() == at.path.parent())
    {
        let Some(previous) = s
            .doc
            .para(at.story, &path)
            .and_then(|p| s.doc.styles.resolve_para(&p.props).numbering)
            .filter(|n| n.num != 0)
        else {
            continue;
        };
        if (0..9).all(|level| {
            let (a, b) = (
                s.doc.numbering.level(current.num, level),
                s.doc.numbering.level(previous.num, level),
            );
            match (a, b) {
                (Some(a), Some(b)) => a.format == b.format && a.text == b.text,
                (None, None) => true,
                _ => false,
            }
        }) {
            return Some(NumRef {
                num: previous.num,
                level: current.level,
            });
        }
    }
    None
}
pub fn continue_previous(s: &mut Session) -> Result<(), String> {
    let previous =
        previous_compatible(s).ok_or(crate::t!("No previous compatible list was found."))?;
    s.run(
        "para.set",
        &json!({"props":{"numbering":{"num":previous.num,"level":previous.level}}}),
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}
pub fn start_at(s: &mut Session, value: u32) -> Result<(), String> {
    if value > 32767 {
        return Err("Invalid list start".into());
    }
    if s.registry.get("leaf.listStart").is_none() {
        let mut specs = s.registry.all().to_vec();
        specs.push(CommandSpec::new(
            "leaf.listStart",
            "Set List Start",
            "Paragraph",
            set_start,
        ));
        s.registry = Arc::new(Registry::new(specs));
    }
    crate::operations::atomic(s, crate::t!("Set Starting Number"), |s| {
        s.run("para.restartNumbering", &json!({}))
            .map_err(|e| e.to_string())?;
        s.run("leaf.listStart", &json!({"value":value}))
            .map(|_| ())
            .map_err(|e| e.to_string())
    })
}
fn set_start(s: &mut Session, args: &Value) -> wordcraft_engine::CmdResult {
    let value = args["value"]
        .as_u64()
        .filter(|v| *v <= 32767)
        .ok_or_else(|| wordcraft_engine::CmdError::Params("Invalid list start".into()))?
        as u32;
    let p = s.sel.focus.clone();
    let n = s
        .doc
        .para_at(&p)
        .and_then(|p| p.props.numbering)
        .ok_or_else(|| wordcraft_engine::CmdError::Failed("Not in a list".into()))?;
    let Some(num) = Arc::make_mut(&mut s.doc.numbering)
        .nums
        .iter_mut()
        .find(|x| x.id == n.num)
    else {
        return Err(wordcraft_engine::CmdError::Failed("No list".into()));
    };
    num.start_overrides.retain(|(level, _)| *level != n.level);
    num.start_overrides.push((n.level, value));
    Ok(json!({}))
}
