//! What the optional assistant reads from the document and the changes it proposes, without GTK.
//! Its changes are tracked changes under its own name: the document shows them, Review lists
//! them, and accepting, rejecting and undoing them is WordCraft's.
use crate::{operations::atomic, selection::select_range};
use serde_json::{Value, json};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
use wordcraft_doc::{
    Paragraph, Path, Pos, StoryRef,
    para::{COLUMN_BREAK, OBJ, PAGE_BREAK},
};
use wordcraft_engine::{Session, proof::lang::normalize_tag};

/// The name that signs its changes.
pub fn author() -> &'static str {
    crate::t!("Assistant")
}

/// The paragraphs a conversation is about, which stay found while the document changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Passage {
    story: StoryRef,
    lines: Vec<Line>,
    /// What was selected inside them.
    pub selected: String,
}
/// A paragraph as the assistant sees it.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    path: Path,
    text: String,
}

/// The selection, or `None` without one.
pub fn selection(s: &Session) -> Option<Passage> {
    if s.sel.is_collapsed() {
        return None;
    }
    let (start, end) = s.sel.ordered();
    // Selecting a whole paragraph ends at the start of the next one.
    let last = end.off == 0 && end.path != start.path;
    let lines = lines(s, start.story)
        .into_iter()
        .filter(|l| l.path >= start.path && (l.path < end.path || l.path == end.path && !last))
        .collect::<Vec<_>>();
    let selected = s.selected_text().trim().to_string();
    (!selected.is_empty() && !lines.is_empty()).then_some(Passage {
        story: start.story,
        lines,
        selected,
    })
}

/// The whole text of the document.
pub fn document(s: &Session) -> Passage {
    Passage {
        story: StoryRef::Body,
        lines: lines(s, StoryRef::Body),
        selected: String::new(),
    }
}

impl Line {
    fn save(&self, story: StoryRef) -> Value {
        let at = Pos {
            story,
            path: self.path.clone(),
            off: 0,
        };
        json!({"at": at, "text": self.text})
    }
    fn load(saved: &Value) -> Option<(StoryRef, Self)> {
        let at: Pos = serde_json::from_value(saved["at"].clone()).ok()?;
        let text = saved["text"].as_str()?.to_string();
        Some((
            at.story,
            Self {
                path: at.path,
                text,
            },
        ))
    }
}

impl Passage {
    /// To find the same paragraphs when the document is opened again.
    pub fn save(&self) -> Value {
        let lines = self.lines.iter().map(|l| l.save(self.story));
        json!({"lines": lines.collect::<Vec<_>>(), "selected": self.selected})
    }
    pub fn load(saved: &Value) -> Option<Self> {
        let lines = saved["lines"].as_array()?.iter().map(Line::load);
        let (stories, lines): (Vec<_>, Vec<_>) =
            lines.collect::<Option<Vec<_>>>()?.into_iter().unzip();
        Some(Self {
            story: *stories.first()?,
            lines,
            selected: saved["selected"].as_str()?.into(),
        })
    }
    /// The same paragraphs as they are now. Their text may have changed since.
    pub fn now(&self, s: &Session) -> Passage {
        let all = lines(s, self.story);
        let mut found: Vec<Line> = Vec::new();
        for line in &self.lines {
            let here = locate(&all, line).or_else(|| all.iter().position(|l| l.path == line.path));
            if let Some(line) = here.map(|i| &all[i])
                && !found.contains(line)
            {
                found.push(line.clone());
            }
        }
        found.sort_by(|a, b| a.path.cmp(&b.path));
        Passage {
            story: self.story,
            lines: found,
            selected: self.selected.clone(),
        }
    }
    /// The numbered paragraphs, for the model.
    pub fn numbered(&self) -> String {
        let mut out = String::new();
        for (n, line) in self.lines.iter().enumerate() {
            out.push_str(&format!("[{}] {}\n", n + 1, line.text));
        }
        out
    }
    /// The first words, to name the conversation.
    pub fn title(&self) -> String {
        self.selected
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }
    /// Where it starts.
    pub fn start(&self) -> Pos {
        Pos {
            story: self.story,
            path: self.lines.first().map_or(Path::top(0), |l| l.path.clone()),
            off: 0,
        }
    }
    /// Select it in the document.
    pub fn select(&self, s: &mut Session) -> Result<(), String> {
        let now = self.now(s);
        let (Some(first), Some(last)) = (now.lines.first(), now.lines.last()) else {
            return Err(crate::t!("The document has changed; try again.").into());
        };
        let at = |path: &Path, off| Pos {
            story: now.story,
            path: path.clone(),
            off,
        };
        let length = |path: &Path| s.doc.para(now.story, path).map_or(0, Paragraph::len);
        let (mut start, mut end) = (at(&first.path, 0), at(&last.path, length(&last.path)));
        // Only the words that were selected, while they are still there.
        if first.path == last.path
            && let Some(p) = s.doc.para(now.story, &first.path)
            && let Some(off) = p.text.find(&self.selected)
        {
            start.off = off;
            end.off = off + self.selected.len();
        }
        select_range(s, &start, &end)
    }
}

/// One change the model asks for, with the numbers of [`Passage::numbered`].
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// The whole new text of a paragraph. Empty removes it.
    Replace(usize, String),
    /// A new paragraph after that one.
    After(usize, String),
}

/// Changes that wait for an answer in the document.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposed {
    /// Its revisions in the document and when they were made.
    revisions: Vec<(u32, String)>,
    /// The new text, for the card.
    pub text: String,
    removes: bool,
    new: Vec<String>,
}

/// Put the changes in the document as suggestions of the assistant, in one undo step. Earlier
/// suggestions of its own in the same paragraphs give way. The error is for the model to read.
pub fn propose(s: &mut Session, passage: &Passage, edits: &[Edit]) -> Result<Proposed, String> {
    propose_in(s, passage, edits, None)
}

/// The same with the language of the new text, for a translation. Without it, or when it is the
/// language the text already has, nothing but the words changes.
pub fn propose_in(
    s: &mut Session,
    passage: &Passage,
    edits: &[Edit],
    language: Option<&str>,
) -> Result<Proposed, String> {
    if s.doc.settings.protection.is_some() {
        return Err("The document is protected and cannot be changed.".into());
    }
    let mut wanted: Vec<(usize, &Edit)> = Vec::new();
    for edit in edits {
        let (Edit::Replace(n, _) | Edit::After(n, _)) = edit;
        if *n == 0 || *n > passage.lines.len() {
            return Err(format!("There is no paragraph {n}."));
        }
        if let Edit::Replace(n, text) = edit {
            if wanted
                .iter()
                .any(|(m, old)| m + 1 == *n && matches!(old, Edit::Replace(..)))
            {
                return Err(format!("Paragraph {n} appears twice."));
            }
            if passage.lines[n - 1].text == *text {
                continue;
            }
        }
        wanted.push((n - 1, edit));
    }
    if wanted.is_empty() {
        return Err("Nothing would change.".into());
    }
    // From the end, so the ones before stay where they are. What goes after a paragraph is put
    // there before the paragraph changes, the last one first.
    wanted.sort_by_key(|(n, edit)| (*n, matches!(edit, Edit::After(..))));
    let signature = format!("{}\u{2060}{}", author(), s.doc.revisions.len());
    let (name, tracking) = (s.author.clone(), s.doc.settings.track_changes);
    let places = [place(s, &s.sel.anchor), place(s, &s.sel.focus)];
    let result = atomic(s, crate::t!("Assistant Suggestion"), |s| {
        for (n, _) in wanted.iter().rev() {
            let path = find(s, passage, *n)?;
            withdraw(s, passage.story, &path)?;
        }
        s.author = signature.clone();
        run(s, "review.trackChanges", json!({"value": true}))?;
        for (n, edit) in wanted.iter().rev() {
            let path = find(s, passage, *n)?;
            match edit {
                Edit::Replace(_, text) => replace(s, passage.story, &path, text)
                    .map_err(|e| format!("Paragraph {}: {e}", n + 1))?,
                Edit::After(_, text) => {
                    let off = s.doc.para(passage.story, &path).map_or(0, Paragraph::len);
                    let at = Pos {
                        story: passage.story,
                        path,
                        off,
                    };
                    select_range(s, &at, &at)?;
                    insert(s, &format!("\r{}", text.replace(OBJ, "")))?;
                }
            }
        }
        if let Some(language) = language.and_then(normalize_tag) {
            run(s, "review.trackChanges", json!({"value": false}))?;
            set_language(s, &signature, &language)?;
        }
        // With the setting as it was: another person's changes may not be tracked.
        run(s, "review.trackChanges", json!({"value": tracking}))?;
        let mut revisions = Vec::new();
        for (i, r) in s.doc.revisions.iter_mut().enumerate() {
            if r.author == signature {
                r.author = author().into();
                revisions.push((i as u32, r.instant().to_string()));
            }
        }
        if revisions.is_empty() {
            return Err("Nothing would change.".into());
        }
        Ok(revisions)
    });
    s.author = name;
    let revisions = result?;
    restore_selection(s, places);
    let new: Vec<String> = wanted
        .iter()
        .map(|(_, edit)| match edit {
            Edit::Replace(_, text) | Edit::After(_, text) => text.clone(),
        })
        .collect();
    let old = |n: &usize| passage.lines[*n].text.clone();
    let removes = new.iter().all(String::is_empty);
    let text = if removes {
        wanted.iter().map(|(n, _)| old(n)).collect::<Vec<_>>()
    } else {
        wanted
            .iter()
            .filter_map(|(n, edit)| match edit {
                Edit::Replace(_, text) if text.is_empty() => None,
                Edit::Replace(_, text) => Some(excerpt(&old(n), text)),
                Edit::After(_, text) => Some(text.clone()),
            })
            .collect()
    };
    Ok(Proposed {
        revisions,
        text: text.join("\n"),
        removes,
        new,
    })
}

impl Proposed {
    /// To recognise its changes when the document is opened again.
    pub fn save(&self) -> Value {
        let made = self.revisions.iter().map(|(_, made)| made);
        json!({
            "made": made.collect::<Vec<_>>(),
            "text": self.text,
            "removes": self.removes,
            "new": self.new,
        })
    }
    /// The file numbers its revisions again, so they are found by when they were made.
    pub fn load(s: &Session, saved: &Value) -> Option<Self> {
        let list = |name: &str| serde_json::from_value::<Vec<String>>(saved[name].clone()).ok();
        let made = list("made")?;
        let revisions = s.doc.revisions.iter().enumerate();
        Some(Self {
            revisions: revisions
                .filter(|(_, r)| r.author == author() && made.iter().any(|m| m == r.instant()))
                .map(|(i, r)| (i as u32, r.instant().to_string()))
                .collect(),
            text: saved["text"].as_str()?.into(),
            removes: saved["removes"].as_bool()?,
            new: list("new")?,
        })
    }
    pub fn removes(&self) -> bool {
        self.removes
    }
    /// Its changes that are still undecided: where each one is in the list of tracked changes.
    fn pending(&self, s: &mut Session) -> Result<Vec<(usize, Pos, Pos)>, String> {
        let list = tracked(s)?;
        Ok(list
            .into_iter()
            .enumerate()
            .filter(|(_, c)| {
                c.revision.is_some_and(|rev| {
                    self.revisions.iter().any(|(i, made)| {
                        *i == rev
                            && is_own(s, Some(rev))
                            && s.doc.revisions[rev as usize].instant() == made
                    })
                })
            })
            .map(|(i, c)| (i, c.start, c.end))
            .collect())
    }
    pub fn is_pending(&self, s: &mut Session) -> bool {
        self.pending(s).is_ok_and(|p| !p.is_empty())
    }
    /// Whether the document has the proposed text, once nothing is pending.
    pub fn is_in(&self, s: &Session) -> bool {
        let all = [StoryRef::Body]
            .into_iter()
            .chain(s.doc.parts.keys().copied().map(StoryRef::Part))
            .flat_map(|story| lines(s, story))
            .map(|l| l.text)
            .collect::<std::collections::HashSet<_>>();
        if self.removes {
            return !self.text.split('\n').any(|t| all.contains(t));
        }
        self.new.iter().all(|t| t.is_empty() || all.contains(t))
    }
    /// Accept or reject it whole, in one undo step. `false` when it is no longer there.
    pub fn resolve(&self, s: &mut Session, accept: bool) -> Result<bool, String> {
        let pending = self.pending(s)?;
        if pending.is_empty() {
            return Ok(false);
        }
        let label = if accept {
            crate::t!("Accept")
        } else {
            crate::t!("Reject")
        };
        atomic(s, label, |s| {
            for (i, ..) in pending.iter().rev() {
                resolve(s, *i, accept)?;
            }
            Ok(true)
        })
    }
    pub fn select(&self, s: &mut Session) -> Result<(), String> {
        let pending = self.pending(s)?;
        match (pending.first(), pending.last()) {
            (Some((_, start, _)), Some((_, _, end))) => select_range(s, start, end),
            _ => Err(crate::t!("This change is out of date. Refresh Review.").into()),
        }
    }
}

/// The sentences of `new` that are not as they were.
fn excerpt(old: &str, new: &str) -> String {
    let same = |a: &mut dyn Iterator<Item = char>, b: &mut dyn Iterator<Item = char>| -> usize {
        a.zip(b)
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum()
    };
    let before = same(&mut old.chars(), &mut new.chars());
    let after = same(&mut old.chars().rev(), &mut new.chars().rev());
    let to = new.len().saturating_sub(after).max(before);
    let text: String = new
        .split_sentence_bound_indices()
        .filter(|(at, t)| at + t.len() > before && *at < to.max(before + 1))
        .map(|(_, t)| t)
        .collect();
    if text.trim().is_empty() {
        new.into()
    } else {
        text.trim().into()
    }
}

/// Where the caret or an end of the selection is, without counting the assistant's changes.
struct Place {
    at: Pos,
    line: Option<Line>,
    off: usize,
}
fn place(s: &Session, at: &Pos) -> Place {
    let text = s.doc.para_at(at).map(|p| (shown(s, p), p.len()));
    let line = text.as_ref().map(|((text, _), _)| Line {
        path: at.path.clone(),
        text: text.clone(),
    });
    let off = text.map_or(0, |((text, pieces), _)| {
        pieces
            .iter()
            .find(|q| at.off < q.place.end)
            .map_or(text.len(), |q| {
                let inside = at.off.saturating_sub(q.place.start);
                q.shown.start + if q.solid { 0 } else { inside }
            })
    });
    Place {
        at: at.clone(),
        line,
        off,
    }
}
/// The caret stays where the person was writing. A selection over the changes would hide them,
/// so it leaves the caret at its start.
fn restore_selection(s: &mut Session, places: [Place; 2]) {
    let find = |place: &Place| -> Pos {
        let Some(line) = &place.line else {
            return place.at.clone();
        };
        let all = lines(s, place.at.story);
        let Some(line) = locate(&all, line).map(|i| &all[i]) else {
            return place.at.clone();
        };
        let Some(p) = s.doc.para(place.at.story, &line.path) else {
            return place.at.clone();
        };
        let (_, pieces) = shown(s, p);
        // At the end of a paragraph, before a new one that is not accepted yet.
        let off = pieces
            .iter()
            .find(|q| place.off < q.shown.end)
            .map(|q| {
                let inside = place.off - q.shown.start;
                q.place.start + if q.solid { 0 } else { inside }
            })
            .or_else(|| pieces.last().map(|q| q.place.end))
            .unwrap_or(0);
        Pos {
            path: line.path.clone(),
            off,
            ..place.at.clone()
        }
    };
    let (anchor, focus) = (find(&places[0]), find(&places[1]));
    let (start, end) = if anchor <= focus {
        (&anchor, &focus)
    } else {
        (&focus, &anchor)
    };
    let covers = start != end
        && s.doc.paths_between(start, end).iter().any(|path| {
            s.doc.para(start.story, path).is_some_and(|p| {
                is_own(s, p.mark.ins)
                    || p.runs
                        .iter()
                        .any(|r| is_own(s, r.props.ins) || is_own(s, r.props.del))
            })
        });
    s.sel = if covers {
        wordcraft_engine::Selection::caret(start.clone())
    } else {
        wordcraft_engine::Selection {
            anchor,
            focus,
            ..s.sel.clone()
        }
    };
    s.clamp_selection();
}

/// Give the text that `author` has just written its language, so that its spelling is checked
/// with the right dictionary.
fn set_language(s: &mut Session, author: &str, language: &str) -> Result<(), String> {
    let main = |tag: &str| tag.split('-').next().unwrap_or_default().to_lowercase();
    // «es» alone: the variety this person uses, when it is the same language.
    let preferred = crate::proofing_defaults::preferred_language();
    let language = if !language.contains('-') && main(&preferred) == main(language) {
        preferred
    } else {
        language.to_string()
    };
    for change in tracked(s)? {
        let new = change
            .revision
            .is_some_and(|r| s.doc.revisions[r as usize].author == author);
        if !new || !change.inserted {
            continue;
        }
        select_range(s, &change.start, &change.end)?;
        let now = crate::proofing_defaults::effective_choice(s);
        if now != "off" && main(&now) != main(&language) {
            crate::proofing_defaults::text(s, &language)?;
        }
    }
    Ok(())
}

struct Tracked {
    inserted: bool,
    start: Pos,
    end: Pos,
    revision: Option<u32>,
}
fn tracked(s: &mut Session) -> Result<Vec<Tracked>, String> {
    let list = run(s, "review.changes", json!({}))?;
    let pos = |v: &Value| serde_json::from_value::<Pos>(v.clone()).map_err(|e| e.to_string());
    let list = list.as_array().ok_or("Invalid revision list")?;
    list.iter()
        .map(|v| {
            let (start, end) = (pos(&v["start"])?, pos(&v["end"])?);
            // The list has no revision, so it is read where the change starts.
            let revision = s.doc.para_at(&start).and_then(|p| {
                let props = p
                    .run_ranges()
                    .find(|(r, _)| r.contains(&start.off))
                    .map_or(&p.mark, |(_, props)| props);
                match v["kind"].as_str() {
                    Some("insert") => props.ins,
                    Some("delete") => props.del,
                    _ => None,
                }
            });
            Ok(Tracked {
                inserted: v["kind"] == "insert",
                start,
                end,
                revision,
            })
        })
        .collect()
}
fn resolve(s: &mut Session, change: usize, accept: bool) -> Result<(), String> {
    let command = if accept {
        "review.accept"
    } else {
        "review.reject"
    };
    run(s, command, json!({ "change": change })).map(|_| ())
}

/// Reject the assistant's undecided changes of a paragraph.
fn withdraw(s: &mut Session, story: StoryRef, path: &Path) -> Result<(), String> {
    let list = tracked(s)?;
    for (i, change) in list.iter().enumerate().rev() {
        // A new paragraph after this one starts at its end, and its own text goes with it.
        let here = change.start.story == story && change.start.path == *path
            || i > 0
                && change.start.story == story
                && change.start.off == 0
                && list[i - 1].start.path == *path
                && list[i - 1].end == change.start;
        if here && change.revision.is_some_and(|r| is_own(s, Some(r))) {
            resolve(s, i, false)?;
        }
    }
    Ok(())
}

fn run(s: &mut Session, command: &str, args: Value) -> Result<Value, String> {
    s.run(command, &args).map_err(|e| e.to_string())
}
/// Exactly this text: quotes and the like were the model's choice.
fn insert(s: &mut Session, text: &str) -> Result<(), String> {
    run(s, "text.insert", json!({"text": text, "raw": true})).map(|_| ())
}

fn is_own(s: &Session, revision: Option<u32>) -> bool {
    revision
        .and_then(|r| s.doc.revisions.get(r as usize))
        .is_some_and(|r| r.author == author())
}

/// The paragraph as it reads without the assistant's undecided changes and with everyone else's
/// accepted, and where each piece of it is. Marks like a comment's are left out; what is not
/// text, like a picture or a footnote, is ⟦1⟧, ⟦2⟧…
fn shown(s: &Session, p: &Paragraph) -> (String, Vec<Piece>) {
    let mut text = String::new();
    let mut pieces: Vec<Piece> = Vec::new();
    let mut runs = p.run_ranges().peekable();
    let (mut object, mut number) = (0, 0);
    for (i, c) in p.text.char_indices() {
        while runs.peek().is_some_and(|(r, _)| r.end <= i) {
            runs.next();
        }
        let props = runs.peek().map(|(_, props)| *props);
        let gone = props.is_some_and(|c| {
            c.del.is_some() && !is_own(s, c.del) || c.ins.is_some() && is_own(s, c.ins)
        });
        let marker = c == OBJ && {
            object += 1;
            p.objects.get(object - 1).is_none_or(|o| o.is_marker())
        };
        if gone || marker {
            continue;
        }
        let at = text.len();
        let solid = matches!(c, OBJ | PAGE_BREAK | COLUMN_BREAK);
        if solid {
            number += 1;
            text.push_str(&format!("⟦{number}⟧"));
        } else {
            text.push(c);
        }
        let end = i + c.len_utf8();
        match pieces.last_mut() {
            Some(last) if !solid && !last.solid && last.place.end == i => {
                last.shown.end = text.len();
                last.place.end = end;
            }
            _ => pieces.push(Piece {
                shown: at..text.len(),
                place: i..end,
                solid,
            }),
        }
    }
    (text, pieces)
}
struct Piece {
    shown: Range<usize>,
    place: Range<usize>,
    solid: bool,
}

fn lines(s: &Session, story: StoryRef) -> Vec<Line> {
    s.doc
        .para_paths(story)
        .into_iter()
        .filter_map(|path| {
            let p = s.doc.para(story, &path)?;
            let (text, _) = shown(s, p);
            // A paragraph the assistant proposes is not there yet.
            let proposed = text.is_empty()
                && !p.runs.is_empty()
                && p.runs.iter().all(|r| is_own(s, r.props.ins));
            (!proposed).then_some(Line { path, text })
        })
        .collect()
}
/// Where the paragraph is now: the nearest one that reads the same.
fn locate(all: &[Line], line: &Line) -> Option<usize> {
    let near = all.partition_point(|l| l.path < line.path);
    (0..all.len())
        .filter(|i| all[*i].text == line.text)
        .min_by_key(|i| i.abs_diff(near))
}
fn find(s: &Session, passage: &Passage, n: usize) -> Result<Path, String> {
    let all = lines(s, passage.story);
    locate(&all, &passage.lines[n])
        .map(|i| all[i].path.clone())
        .ok_or_else(|| format!("Paragraph {} has changed since you read it.", n + 1))
}

/// Turn a paragraph into `new`, changing only the words that differ.
fn replace(s: &mut Session, story: StoryRef, path: &Path, new: &str) -> Result<(), String> {
    let p = s
        .doc
        .para(story, path)
        .ok_or("The paragraph is not there.")?
        .clone();
    let (old, pieces) = shown(s, &p);
    let (before, after) = (tokens(&old), tokens(new));
    let solid = |list: &[&str]| -> Vec<String> {
        list.iter()
            .filter(|t| is_solid(t))
            .map(|t| t.to_string())
            .collect()
    };
    if solid(&before) != solid(&after) {
        return Err(
            "marks like ⟦1⟧ are pictures, notes or breaks. Keep all of them, in the same order."
                .into(),
        );
    }
    let at = |off| Pos {
        story,
        path: path.clone(),
        off,
    };
    let next = path.with_last(path.last() + 1);
    if new.is_empty() && s.doc.para(story, &next).is_some() {
        let end = Pos {
            path: next,
            ..at(0)
        };
        select_range(s, &at(0), &end)?;
        return run(s, "text.delete", json!({})).map(|_| ());
    }
    // Where each word starts in the text shown.
    let mut starts = vec![0];
    for token in &before {
        starts.push(starts[starts.len() - 1] + token.len());
    }
    let places = |words: &Range<usize>| -> Vec<Range<usize>> {
        let (from, to) = (starts[words.start], starts[words.end]);
        pieces
            .iter()
            .filter(|q| !q.solid && q.shown.start < to && q.shown.end > from)
            .map(|q| {
                let start = q.place.start + from.saturating_sub(q.shown.start);
                start..q.place.end - q.shown.end.saturating_sub(to)
            })
            .collect()
    };
    let look = |word: usize| {
        let off = places(&(word..word + 1)).first().map(|r| r.start)?;
        let (_, props) = p.run_ranges().find(|(r, _)| r.contains(&off))?;
        let mut props = props.clone();
        (props.ins, props.del) = (None, None);
        Some(props)
    };
    let uniform = |words: Range<usize>| {
        let first = look(words.start);
        words.clone().all(|w| look(w) == first)
    };
    for (gone, text) in differences(&before, &after, &uniform).into_iter().rev() {
        let places = places(&gone);
        for place in places.iter().skip(1).rev() {
            select_range(s, &at(place.start), &at(place.end))?;
            run(s, "text.delete", json!({}))?;
        }
        if let Some(place) = places.first() {
            select_range(s, &at(place.start), &at(place.end))?;
            if text.is_empty() {
                run(s, "text.delete", json!({}))?;
                continue;
            }
        } else {
            // After the word before it, so it looks like that one.
            let from = starts[gone.start];
            let off = pieces
                .iter()
                .rev()
                .find(|q| q.shown.start < from)
                .map(|q| q.place.end - q.shown.end.saturating_sub(from))
                .or_else(|| pieces.first().map(|q| q.place.start))
                .unwrap_or(0);
            select_range(s, &at(off), &at(off))?;
        }
        insert(s, &text)?;
    }
    Ok(())
}

fn is_solid(token: &str) -> bool {
    token
        .strip_prefix('⟦')
        .and_then(|t| t.strip_suffix('⟧'))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}
/// Words, spaces and signs, with each ⟦1⟧ whole.
fn tokens(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut rest, mut from) = (text, 0);
    while let Some(start) = rest[from..].find('⟦').map(|i| i + from) {
        let end = rest[start..].find('⟧').map(|i| start + i + '⟧'.len_utf8());
        match end.filter(|end| is_solid(&rest[start..*end])) {
            Some(end) => {
                out.extend(rest[..start].split_word_bounds());
                out.push(&rest[start..end]);
                (rest, from) = (&rest[end..], 0);
            }
            None => from = start + '⟦'.len_utf8(),
        }
    }
    out.extend(rest.split_word_bounds());
    out
}

fn letters(words: &[&str]) -> usize {
    words
        .iter()
        .flat_map(|w| w.chars())
        .filter(|c| c.is_alphanumeric())
        .count()
}

/// The words that go and what comes in their place, in order. Words left alone between two
/// changes go too when they are so few that the change would be harder to read, unless they
/// look different from the words around them.
fn differences(
    old: &[&str],
    new: &[&str],
    uniform: &dyn Fn(Range<usize>) -> bool,
) -> Vec<(Range<usize>, String)> {
    let kept = common(old, new);
    let same: usize = kept.iter().map(|(i, _)| letters(&old[*i..i + 1])).sum();
    let few = if same * 2 < letters(new) { 14 } else { 3 };
    let mut out: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    for (a, b) in kept.into_iter().chain([(old.len(), new.len())]) {
        if a > i || b > j {
            match out.last_mut() {
                Some((gone, come))
                    if gone.end < i
                        && letters(&old[gone.end..i]) <= few
                        && !old[gone.end..i].iter().any(|t| is_solid(t))
                        && uniform(gone.start..a.max(i)) =>
                {
                    gone.end = a;
                    come.end = b;
                }
                _ => out.push((i..a, j..b)),
            }
        }
        (i, j) = (a + 1, b + 1);
    }
    out.into_iter()
        .map(|(gone, come)| (gone, new[come].concat()))
        .collect()
}

/// The longest list of words that both have, in order. What is not text always matches.
fn common(old: &[&str], new: &[&str]) -> Vec<(usize, usize)> {
    let solid =
        |list: &[&str]| -> Vec<usize> { (0..list.len()).filter(|i| is_solid(list[*i])).collect() };
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    let stops = solid(old).into_iter().zip(solid(new)).map(|p| (p, true));
    for ((a, b), stop) in stops.chain([((old.len(), new.len()), false)]) {
        stretch(&old[i..a], &new[j..b], i, j, &mut out);
        if stop {
            out.push((a, b));
        }
        (i, j) = (a + 1, b + 1);
    }
    out
}
fn stretch(old: &[&str], new: &[&str], i: usize, j: usize, out: &mut Vec<(usize, usize)>) {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let end = old[start..]
        .iter()
        .rev()
        .zip(new[start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    out.extend((0..start).map(|k| (i + k, j + k)));
    let (a, b) = (&old[start..old.len() - end], &new[start..new.len() - end]);
    // Too long to compare word by word: it changes whole.
    if a.len().saturating_mul(b.len()) <= 4_000_000 {
        let width = b.len() + 1;
        let mut table = vec![0u32; (a.len() + 1) * width];
        for x in (0..a.len()).rev() {
            for y in (0..b.len()).rev() {
                table[x * width + y] = if a[x] == b[y] {
                    table[(x + 1) * width + y + 1] + 1
                } else {
                    table[(x + 1) * width + y].max(table[x * width + y + 1])
                };
            }
        }
        let (mut x, mut y) = (0, 0);
        while x < a.len() && y < b.len() {
            if a[x] == b[y] {
                out.push((i + start + x, j + start + y));
                (x, y) = (x + 1, y + 1);
            } else if table[(x + 1) * width + y] >= table[x * width + y + 1] {
                x += 1;
            } else {
                y += 1;
            }
        }
    }
    out.extend((0..end).map(|k| (i + old.len() - end + k, j + new.len() - end + k)));
}
