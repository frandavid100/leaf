//! Explicit list choices use public WordCraft commands; counters remain engine-owned.
use serde_json::{Value, json};
use std::{collections::BTreeSet, sync::Arc};
use wordcraft_doc::{
    StoryRef,
    numbering::{ListKind, levels_for},
    props::NumRef,
    section::NumFormat,
};
use wordcraft_engine::{CmdError, CommandSpec, Registry, Session};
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
        return Err(crate::t!("Select only numbered or only unnumbered paragraphs. Numbering that comes from a heading style is changed in Customize List.").into());
    }
    if ListKind::parse(kind).is_some_and(|k| !k.is_bullet())
        && let Some(nums) = redesignable(s)
    {
        return redesign(s, kind, &nums);
    }
    s.run(command, args).map(|_| ()).map_err(|e| e.to_string())
}
/// WordCraft's own command restarts a list when its design changes. Change the levels of the
/// whole list instead, so its numbers, levels and starting values continue (#261).
fn redesign(s: &mut Session, kind: &str, nums: &BTreeSet<u32>) -> Result<(), String> {
    if s.registry.get("leaf.listDesign").is_none() {
        let mut specs = s.registry.all().to_vec();
        specs.push(CommandSpec::new(
            "leaf.listDesign",
            "Numbering",
            "Paragraph",
            set_design,
        ));
        s.registry = Arc::new(Registry::new(specs));
    }
    s.run("leaf.listDesign", &json!({"kind":kind,"nums":nums}))
        .map(|_| ())
        .map_err(|e| e.to_string())
}
/// The new levels belong to each list, not to the definition it can share with other lists.
fn set_design(s: &mut Session, args: &Value) -> wordcraft_engine::CmdResult {
    let invalid = || CmdError::Params("Invalid list design".into());
    let kind = args["kind"]
        .as_str()
        .and_then(ListKind::parse)
        .ok_or_else(invalid)?;
    let nums: BTreeSet<u32> =
        serde_json::from_value(args["nums"].clone()).map_err(|_| invalid())?;
    for id in &nums {
        let levels = levels_for(kind)
            .into_iter()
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
