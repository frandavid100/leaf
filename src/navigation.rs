//! Read the resolved heading levels; never infer headings from font size or names.
use wordcraft_doc::{Document, Pos, StoryRef};

/// Use the actual preceding line tops, including paragraph spacing. Near a
/// page boundary, use the available context on that page rather than jumping
/// into another page/column and losing the heading's section.
pub fn heading_view_target(
    session: &mut wordcraft_engine::Session,
    target: &Pos,
) -> Option<(usize, f32)> {
    let layout = session.layout();
    let caret = layout.caret_on(target, session.page_hint)?;
    let mut preceding = std::collections::VecDeque::with_capacity(3);
    for item in &layout.pages.get(caret.page)?.items {
        if let wordcraft_engine::layout::Placed::Lines {
            story,
            path,
            para,
            l0,
            l1,
            y,
            ..
        } = item
        {
            if *story == target.story && path < &target.path {
                for line in &para.lines[*l0..*l1] {
                    let top = *y + line.top - para.lines[*l0].top;
                    if top < caret.top {
                        if preceding.len() == 3 {
                            preceding.pop_front();
                        }
                        preceding.push_back(top);
                    }
                }
            }
        }
    }
    Some((
        caret.page,
        preceding
            .front()
            .copied()
            .unwrap_or(caret.top - caret.height * 2.5),
    ))
}
#[derive(Clone, Debug)]
pub struct Heading {
    pub pos: Pos,
    pub level: u8,
    pub text: String,
}

/// Body bookmarks belong to the last preceding heading, including marks in that
/// heading's own paragraph. A missing owner keeps front matter navigable.
#[derive(Clone, Debug)]
pub struct Bookmark {
    pub name: String,
    pub pos: Pos,
    pub heading: Option<usize>,
}

pub fn bookmarks(doc: &Document, headings: &[Heading]) -> Vec<Bookmark> {
    doc.bookmarks()
        .into_iter()
        .filter(|(name, _)| !name.starts_with('_'))
        .map(|(name, pos)| Bookmark {
            heading: headings.iter().rposition(|h| h.pos <= pos),
            name,
            pos,
        })
        .collect()
}
/// Body text belongs to the nearest preceding heading, regardless of page.
pub fn containing_heading(headings: &[Heading], pos: &Pos) -> Option<usize> {
    (pos.story == StoryRef::Body)
        .then(|| headings.iter().rposition(|h| h.pos <= *pos))
        .flatten()
}
pub fn headings(doc: &Document) -> Vec<Heading> {
    let mut counters = wordcraft_doc::numbering::Counters::default();
    doc.para_paths(StoryRef::Body)
        .into_iter()
        .filter_map(|path| {
            let pos = Pos {
                story: StoryRef::Body,
                path,
                off: 0,
            };
            let p = doc.para_at(&pos)?;
            let resolved = doc.styles.resolve_para(&p.props);
            let number = doc
                .styles
                .counted_list(p)
                .and_then(|n| counters.next_label(&doc.numbering, n.num, n.level))
                .filter(|(label, def)| {
                    !label.is_empty()
                        && !matches!(
                            def.format,
                            wordcraft_doc::section::NumFormat::Bullet
                                | wordcraft_doc::section::NumFormat::None
                        )
                });
            let level = resolved.outline_level.filter(|l| *l < 9)?;
            let text = wordcraft_doc::para::one_line(&p.plain_text());
            if text.is_empty() || resolved.style.starts_with("TOC") {
                return None;
            }
            let text = match number {
                Some((label, def))
                    if def.suffix == wordcraft_doc::numbering::LevelSuffix::Nothing =>
                {
                    format!("{label}{text}")
                }
                Some((label, _)) => format!("{label} {text}"),
                None => text,
            };
            Some(Heading { pos, level, text })
        })
        .collect()
}
/// Pages that follow one another under the same heading, for the page thumbnails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageGroup {
    /// First page, from zero. The group lasts until the next one.
    pub page: usize,
    pub heading: usize,
    pub text: String,
    /// Where `move_section` takes it to swap places with the one before or after.
    pub up: Option<usize>,
    pub down: Option<usize>,
}

/// Group the pages by the main headings, which are the highest level used more than once: a
/// document often has a single Heading 1 for its title and its chapters below. Higher headings
/// start a group too. A page belongs to the first of them that starts on it, or else to the one
/// it continues, which goes first when it has no page yet. Nothing is stored in the document. Without two groups there is nothing to tell
/// apart, and the list is empty.
pub fn page_groups(session: &mut wordcraft_engine::Session) -> Vec<PageGroup> {
    use wordcraft_engine::layout::Placed;
    let all = headings(&session.doc);
    let Some(main) = (0..9).find(|level| all.iter().filter(|h| h.level == *level).count() > 1)
    else {
        return Vec::new();
    };
    let starts: Vec<usize> = (0..all.len()).filter(|i| all[*i].level <= main).collect();
    let layout = session.layout();
    let mut groups: Vec<PageGroup> = Vec::new();
    let mut last = None;
    for (page, placed) in layout.pages.iter().enumerate() {
        let on_page = || {
            placed.items.iter().filter_map(|item| match item {
                Placed::Lines {
                    story: StoryRef::Body,
                    path,
                    l0: 0,
                    ..
                } => starts
                    .binary_search_by(|i| all[*i].pos.path.cmp(path))
                    .ok()
                    .map(|at| starts[at]),
                _ => None,
            })
        };
        // A part that began below another on the page before has no page of its own yet.
        let unseen = last.filter(|last| groups.last().is_none_or(|g| g.heading != *last));
        if let Some(heading) = unseen.or_else(|| on_page().min()).or(last) {
            if groups.last().is_none_or(|g| g.heading != heading) {
                let (up, down) = section_swaps(&all, heading);
                groups.push(PageGroup {
                    page,
                    heading,
                    text: all[heading].text.clone(),
                    up,
                    down,
                });
            }
        }
        last = on_page().max().or(last);
    }
    if groups.len() < 2 {
        groups.clear();
    }
    groups
}

/// The destinations that exchange a heading with its neighbours of the same level.
fn section_swaps(all: &[Heading], i: usize) -> (Option<usize>, Option<usize>) {
    let level = all[i].level;
    let up = (0..i)
        .rev()
        .find(|j| all[*j].level <= level)
        .filter(|j| all[*j].level == level);
    let after = |i: usize| (i + 1..all.len()).find(|j| all[*j].level <= level);
    let down = after(i)
        .filter(|j| all[*j].level == level)
        .map(|next| after(next).unwrap_or(all.len()));
    (up, down)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wordcraft_engine::Session;
    #[test]
    fn a_break_in_a_heading_is_a_space_in_its_name() {
        for mark in ['\u{e}', '\u{c}'] {
            let mut s = Session::new(Document::from_text(&format!("{mark}Kilns{mark}and clay")));
            s.run("para.heading1", &json!({})).unwrap();
            assert_eq!(headings(&s.doc)[0].text, "Kilns and clay");
        }
    }
    /// One paragraph for each item: its heading level, 0 for body text, and whether it starts a
    /// page.
    fn paged(parts: &[(u8, bool, &str)]) -> Session {
        let text = parts.iter().map(|p| p.2).collect::<Vec<_>>().join("\n");
        let mut s = Session::new(Document::from_text(&text));
        for (i, (level, new_page, _)) in parts.iter().enumerate() {
            s.run("caret.set", &json!({"pos": Pos::body(i as u32, 0)}))
                .unwrap();
            if *level > 0 {
                s.run(&format!("para.heading{level}"), &json!({})).unwrap();
            }
            if *new_page {
                s.run("para.pageBreakBefore", &json!({})).unwrap();
            }
        }
        s
    }
    fn names(s: &mut Session) -> Vec<(usize, String)> {
        page_groups(s)
            .into_iter()
            .map(|g| (g.page, g.text))
            .collect()
    }
    fn named(list: &[(usize, &str)]) -> Vec<(usize, String)> {
        list.iter().map(|(p, t)| (*p, (*t).to_owned())).collect()
    }
    #[test]
    fn pages_are_grouped_by_the_main_headings() {
        // A cover, chapters with sections, and a chapter that starts in the middle of a page.
        let mut s = paged(&[
            (0, false, "Cover"),
            (1, true, "One"),
            (2, true, "Inside"),
            (1, false, "Two"),
            (0, true, "More of two"),
            (1, true, "Three"),
        ]);
        assert_eq!(s.layout().pages.len(), 5);
        assert_eq!(
            names(&mut s),
            named(&[(1, "One"), (2, "Two"), (4, "Three")])
        );
    }
    #[test]
    fn a_part_that_goes_on_to_the_next_page_is_not_skipped() {
        let mut s = paged(&[
            (1, false, "One"),
            (1, false, "Short"),
            (1, false, "Two"),
            (0, true, "More of two"),
            (1, false, "Three"),
            (0, true, "More of three"),
            (1, false, "Four"),
            (0, true, "More of four"),
            (1, false, "Five"),
        ]);
        assert_eq!(
            names(&mut s),
            named(&[(0, "One"), (1, "Two"), (2, "Three"), (3, "Four")])
        );
    }
    #[test]
    fn a_single_title_leaves_the_groups_to_the_next_level() {
        let mut s = paged(&[
            (1, false, "Title"),
            (2, true, "One"),
            (2, false, "Short"),
            (0, true, "More of short"),
            (2, true, "Two"),
        ]);
        assert_eq!(
            names(&mut s),
            named(&[(0, "Title"), (1, "One"), (2, "Short"), (3, "Two")])
        );
    }
    #[test]
    fn pages_without_several_headings_have_no_groups() {
        assert!(page_groups(&mut paged(&[(0, false, "One"), (0, true, "Two")])).is_empty());
        assert!(page_groups(&mut paged(&[(1, false, "One"), (0, true, "Two")])).is_empty());
        assert!(page_groups(&mut paged(&[(1, false, "One"), (1, false, "Two")])).is_empty());
    }
    #[test]
    fn groups_exchange_places_with_their_neighbours() {
        let mut s = paged(&[
            (1, false, "Title"),
            (2, true, "One"),
            (3, false, "Inside"),
            (2, true, "Two"),
            (2, true, "Three"),
        ]);
        let groups = page_groups(&mut s);
        let moves: Vec<_> = groups.iter().map(|g| (g.up, g.down)).collect();
        assert_eq!(
            moves,
            [
                (None, None),
                (None, Some(4)),
                (Some(1), Some(5)),
                (Some(3), None)
            ]
        );
        move_section(&mut s, groups[1].heading, groups[1].down.unwrap()).unwrap();
        assert_eq!(
            names(&mut s),
            named(&[(0, "Title"), (1, "Two"), (2, "One"), (3, "Three")])
        );
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!(page_groups(&mut s), groups);
    }
    #[test]
    fn active_heading_uses_body_boundaries_and_nearest_nested_section() {
        let h = vec![
            Heading {
                pos: Pos::body(1, 0),
                level: 0,
                text: "Top".into(),
            },
            Heading {
                pos: Pos::body(3, 0),
                level: 1,
                text: "Nested".into(),
            },
            Heading {
                pos: Pos::body(6, 0),
                level: 0,
                text: "Next".into(),
            },
        ];
        for (p, expected) in [
            (0, None),
            (1, Some(0)),
            (2, Some(0)),
            (3, Some(1)),
            (5, Some(1)),
            (6, Some(2)),
            (9, Some(2)),
        ] {
            assert_eq!(containing_heading(&h, &Pos::body(p, 0)), expected);
        }
        let mut p = Pos::body(4, 0);
        p.story = StoryRef::Part(1);
        assert_eq!(containing_heading(&h, &p), None);
    }
    #[test]
    fn bookmarks_follow_the_nearest_heading_and_refresh_after_outline_edits() {
        let mut s = Session::new(Document::from_text("Preface\nTop\nBody\nSub\nMore\nNext"));
        for (para, command) in [
            (1, "para.heading1"),
            (3, "para.heading2"),
            (5, "para.heading1"),
        ] {
            s.run("caret.set", &json!({"pos": Pos::body(para, 0)}))
                .unwrap();
            s.run(command, &json!({})).unwrap();
        }
        for (para, name) in [
            (0, "Front"),
            (1, "Title"),
            (2, "Main"),
            (4, "Nested"),
            (5, "Last"),
        ] {
            s.run("caret.set", &json!({"pos": Pos::body(para, 1)}))
                .unwrap();
            crate::annotations::add_bookmark(&mut s, name).unwrap();
        }
        s.run("insert.bookmark", &json!({"name":"_internal"}))
            .unwrap();
        let rev = s.rev();
        let marks = bookmarks(&s.doc, &headings(&s.doc));
        assert_eq!(
            marks.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
            ["Front", "Title", "Main", "Nested", "Last"]
        );
        assert_eq!(
            marks.iter().map(|m| m.heading).collect::<Vec<_>>(),
            [None, Some(0), Some(0), Some(1), Some(2)]
        );
        assert_eq!(
            s.rev(),
            rev,
            "navigation snapshots do not edit the document"
        );
        s.run("caret.set", &json!({"pos": Pos::body(3, 0)}))
            .unwrap();
        s.run("outline.level", &json!({"level":"body"})).unwrap();
        assert_eq!(bookmarks(&s.doc, &headings(&s.doc))[3].heading, Some(0));
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!(bookmarks(&s.doc, &headings(&s.doc))[3].heading, Some(1));
    }
    #[test]
    fn inherited_levels_explicit_body_and_undo_are_respected() {
        let mut s = Session::new(Document::from_text("Sección\nSubsección\nTexto"));
        s.run("para.heading1", &json!({})).unwrap();
        s.run("caret.set", &json!({"pos":Pos::body(1,0)})).unwrap();
        s.run("para.heading2", &json!({})).unwrap();
        let h = headings(&s.doc);
        assert_eq!(h.iter().map(|h| h.level).collect::<Vec<_>>(), vec![0, 1]);
        assert_eq!(h[1].text, "Subsección");
        s.run("outline.level", &json!({"level":"body"})).unwrap();
        assert_eq!(headings(&s.doc).len(), 1);
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!(headings(&s.doc).len(), 2);
    }
}

/// Each noninitial section starts after the preceding section's final body block.
pub fn section_starts(doc: &Document) -> Vec<(usize, Pos)> {
    let sections = doc.sections();
    if sections.len() < 2 {
        return Vec::new();
    }
    let paths = doc.para_paths(StoryRef::Body);
    sections
        .windows(2)
        .enumerate()
        .filter_map(|(index, pair)| {
            let path = paths
                .iter()
                .find(|path| {
                    path.0.first().is_some_and(|block| {
                        (*block as usize) > pair[0].0 && (*block as usize) <= pair[1].0
                    })
                })?
                .clone();
            Some((
                index + 2,
                Pos {
                    story: StoryRef::Body,
                    path,
                    off: 0,
                },
            ))
        })
        .collect()
}

/// Read-only element index. Positions are canonical anchors, including nested
/// table cells and floating images; previews never become an editable model.
#[derive(Clone, Debug)]
pub struct Element {
    pub kind: u32,
    pub pos: Pos,
    pub label: String,
    pub object: bool,
    pub table: Option<wordcraft_doc::Path>,
    pub owner: Option<Pos>,
}
pub fn elements(doc: &Document) -> Vec<Element> {
    use wordcraft_doc::para::{InlineObject as O, NoteKind};
    let mut out = Vec::new();
    let mut tables = std::collections::HashSet::new();
    let mut ordinals = [0usize; 13];
    for path in doc.para_paths(StoryRef::Body) {
        let Some(p) = doc.para(StoryRef::Body, &path) else {
            continue;
        };
        let mut table_path = path.clone();
        while let Some((table, _, _)) = table_path.cell() {
            if tables.insert(table.clone()) {
                ordinals[4] += 1;
                out.push(Element {
                    kind: 4,
                    pos: Pos {
                        story: StoryRef::Body,
                        path: path.clone(),
                        off: 0,
                    },
                    label: crate::i18n::interpolate(
                        crate::t!("Table {number}"),
                        &[("number", ordinals[4].to_string())],
                    ),
                    object: false,
                    table: Some(table.clone()),
                    owner: None,
                });
            }
            table_path = table;
        }
        for off in p.object_offsets() {
            let Some(o) = p.object_at(off) else { continue };
            let (kind, title, preview) = match o {
                O::Image { alt, .. } => (3, crate::t!("Image"), alt.clone()),
                O::NoteRef { kind, id, .. } => (
                    if *kind == NoteKind::Footnote { 7 } else { 8 },
                    if *kind == NoteKind::Footnote {
                        crate::t!("Footnote")
                    } else {
                        crate::t!("Endnote")
                    },
                    doc.para_paths(StoryRef::Part(*id))
                        .first()
                        .and_then(|p| doc.para(StoryRef::Part(*id), p))
                        .map(|p| p.plain_text())
                        .unwrap_or_default(),
                ),
                O::Equation { linear, .. } => (9, crate::t!("Equation"), linear.clone()),
                O::Field { instr, .. } | O::FieldStart { instr, .. } => {
                    let field = wordcraft_engine::cmd::references::FieldCode::parse(instr);
                    if field.name == "TOC" {
                        (5, crate::t!("Table of Contents"), String::new())
                    } else if field.name == "SEQ" && p.props.style.as_deref() == Some("Caption") {
                        (6, crate::t!("Caption"), p.plain_text())
                    } else {
                        (11, crate::t!("Automatic Fields"), instr.clone())
                    }
                }
                _ => continue,
            };
            ordinals[kind as usize] += 1;
            let preview = wordcraft_doc::para::one_line(&preview)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(70)
                .collect::<String>();
            let label = if preview.is_empty() {
                format!("{title} {}", ordinals[kind as usize])
            } else {
                format!("{title}: {preview}")
            };
            out.push(Element {
                kind,
                pos: Pos {
                    story: StoryRef::Body,
                    path: path.clone(),
                    off,
                },
                label,
                object: !matches!(o, O::FieldStart { .. }),
                table: None,
                owner: None,
            });
        }
        let mut previous = None;
        for (range, props) in p.run_ranges() {
            let link = doc
                .styles
                .resolve_char(p.props.style.as_deref(), props)
                .link;
            if let Some(url) = link.as_ref().filter(|u| previous.as_ref() != Some(*u)) {
                let text = p
                    .text
                    .get(range.clone())
                    .unwrap_or("")
                    .replace(wordcraft_doc::para::OBJ, "");
                let preview = if text.trim().is_empty() {
                    url.as_str()
                } else {
                    text.trim()
                };
                out.push(Element {
                    kind: 10,
                    pos: Pos {
                        story: StoryRef::Body,
                        path: path.clone(),
                        off: range.start,
                    },
                    label: format!(
                        "{}: {}",
                        crate::t!("Link"),
                        preview.chars().take(70).collect::<String>()
                    ),
                    object: false,
                    table: None,
                    owner: None,
                });
            }
            previous = link;
        }
    }
    for caption in crate::captions::all(doc) {
        let owner = out
            .iter()
            .find(|e| match &caption.owner {
                crate::captions::Target::Image(p) => e.kind == 3 && e.pos == *p,
                crate::captions::Target::Table { path, .. } => {
                    e.kind == 4 && e.table.as_ref() == Some(path)
                }
            })
            .map(|e| e.pos.clone());
        let label = crate::captions::text(doc, &caption);
        for e in &mut out {
            if e.kind == 6 && e.pos.story == caption.pos.story && e.pos.path == caption.pos.path {
                e.owner = owner.clone();
            }
            if caption.visible
                && (match &caption.owner {
                    crate::captions::Target::Image(p) => e.kind == 3 && e.pos == *p,
                    crate::captions::Target::Table { path, .. } => {
                        e.kind == 4 && e.table.as_ref() == Some(path)
                    }
                })
                && !label.is_empty()
            {
                e.label = label.chars().take(90).collect();
            }
        }
    }
    out.retain(|e| {
        let visible = doc
            .para_at(&e.pos)
            .is_none_or(|p| p.mark.hidden != Some(true));
        visible
    });
    out.sort_by(|a, b| {
        a.pos
            .cmp(&b.pos)
            // A table and the first inline object in its first cell can share
            // a position. List containers before their children at that anchor.
            .then_with(|| b.table.is_some().cmp(&a.table.is_some()))
            .then_with(|| {
                a.table
                    .as_ref()
                    .map(|p| p.0.len())
                    .cmp(&b.table.as_ref().map(|p| p.0.len()))
            })
            .then(a.kind.cmp(&b.kind))
            .then(a.table.cmp(&b.table))
    });
    out
}

/// Active navigation targets use their actual canonical extent, not merely the
/// nearest paragraph. A table is a fallback container for its nested objects.
pub fn element_contains(s: &wordcraft_engine::Session, e: &Element, focus: &Pos) -> bool {
    if let Some(cells) = s.cell_range() {
        return e.kind == 4 && e.table.as_ref() == Some(&cells.table) && e.pos.story == cells.story;
    }
    match e.kind {
        4 => e
            .table
            .as_ref()
            .is_some_and(|table| focus.story == e.pos.story && focus.path.0.starts_with(&table.0)),
        5 => crate::references::toc_span_at(s, focus).is_some_and(|(a, _)| a.path == e.pos.path),
        6 => focus.story == e.pos.story && focus.path == e.pos.path,
        7 | 8 => match s.doc.para_at(&e.pos).and_then(|p| p.object_at(e.pos.off)) {
            Some(wordcraft_doc::para::InlineObject::NoteRef { id, .. })
                if focus.story == StoryRef::Part(*id) =>
            {
                true
            }
            _ => {
                focus.story == e.pos.story
                    && focus.path == e.pos.path
                    && (e.pos.off..=e.pos.off + wordcraft_doc::para::OBJ.len_utf8())
                        .contains(&focus.off)
            }
        },
        10 => {
            focus.story == e.pos.story
                && focus.path == e.pos.path
                && crate::links::range_at(s, focus).is_some_and(|(a, _, _)| a == e.pos)
        }
        _ => {
            focus.story == e.pos.story
                && focus.path == e.pos.path
                && (e.pos.off..=e.pos.off + wordcraft_doc::para::OBJ.len_utf8())
                    .contains(&focus.off)
        }
    }
}

/// Activate the typed canonical destination, even when several entries share
/// the first paragraph of a table. Navigation remains a pure selection change.
pub fn activate_element(s: &mut wordcraft_engine::Session, e: &Element) -> Result<(), String> {
    if let Some(table) = &e.table {
        let path = s
            .doc
            .para_paths(e.pos.story)
            .into_iter()
            .find(|p| p.cell().is_some_and(|(t, _, _)| &t == table))
            .ok_or(crate::t!("There is no table at this position"))?;
        crate::selection::set_caret(
            s,
            &Pos {
                story: e.pos.story,
                path,
                off: 0,
            },
            false,
        )?;
        s.run("table.selectTable", &serde_json::json!({}))
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    if e.object {
        if let Some(wordcraft_doc::para::InlineObject::NoteRef { id, .. }) =
            s.doc.para_at(&e.pos).and_then(|p| p.object_at(e.pos.off))
        {
            let pos = s.doc.start_of(StoryRef::Part(*id));
            return crate::selection::set_caret(s, &pos, false);
        }
        return crate::selection::select_range(
            s,
            &e.pos,
            &Pos {
                off: e.pos.off + wordcraft_doc::para::OBJ.len_utf8(),
                ..e.pos.clone()
            },
        );
    }
    crate::selection::set_caret(s, &e.pos, false)
}

/// Move an intact heading subtree as a registered engine command.
/// WordCraft keeps the document, protection, revision and history authoritative.
pub fn move_section(
    s: &mut wordcraft_engine::Session,
    source: usize,
    destination: usize,
) -> Result<(), String> {
    use wordcraft_engine::{CommandSpec, Registry};
    if s.registry.get("leaf.moveSection").is_none() {
        let mut specs = s.registry.all().to_vec();
        specs.push(CommandSpec::new(
            "leaf.moveSection",
            "Move Section",
            "Navigation",
            move_command,
        ));
        s.registry = std::sync::Arc::new(Registry::new(specs));
    }
    s.run(
        "leaf.moveSection",
        &serde_json::json!({"source":source,"destination":destination}),
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}
fn move_command(
    s: &mut wordcraft_engine::Session,
    v: &serde_json::Value,
) -> wordcraft_engine::CmdResult {
    use wordcraft_engine::{CmdError, Selection};
    let source = v["source"]
        .as_u64()
        .ok_or_else(|| CmdError::Params("Missing source".into()))? as usize;
    let destination = v["destination"]
        .as_u64()
        .ok_or_else(|| CmdError::Params("Missing destination".into()))?
        as usize;
    let hs = headings(&s.doc);
    let h = hs
        .get(source)
        .ok_or_else(|| CmdError::Params("Missing heading".into()))?;
    if h.pos.path.0.len() != 1 {
        return Err(CmdError::Failed(
            wordcraft_gnome::t!("Headings inside tables cannot be moved as sections.").into(),
        ));
    }
    let start = h.pos.path.0[0] as usize;
    let end = hs
        .iter()
        .skip(source + 1)
        .find(|other| other.level <= h.level && other.pos.path.0.len() == 1)
        .map(|h| h.pos.path.0[0] as usize)
        .unwrap_or(s.doc.body.len());
    let target = if destination == hs.len() {
        s.doc.body.len()
    } else {
        let h = hs
            .get(destination)
            .ok_or_else(|| CmdError::Params("Missing destination heading".into()))?;
        if h.pos.path.0.len() != 1 {
            return Err(CmdError::Failed(
                wordcraft_gnome::t!("Choose a heading outside a table.").into(),
            ));
        }
        h.pos.path.0[0] as usize
    };
    if (start..=end).contains(&target) {
        return Ok(serde_json::json!({}));
    }
    let (lo, hi) = if target < start {
        (target, end)
    } else {
        (start, target)
    };
    if s.doc.settings.track_changes
        || s.doc.body[lo..hi]
            .iter()
            .any(|b| b.as_para().is_some_and(|p| p.section.is_some()))
    {
        return Err(CmdError::Failed(wordcraft_gnome::t!("Sections cannot move across page-section breaks or while tracking changes. The document has been kept unchanged.").into()));
    }
    // Blocks carry their inline references, child tables, images and annotation IDs.
    // Session::run provides protection, rollback, revision and a single history step.
    if target < start {
        s.doc.body[lo..hi].rotate_right(end - start)
    } else {
        s.doc.body[lo..hi].rotate_left(end - start)
    }
    let new_start = if target < start {
        target
    } else {
        target - (end - start)
    };
    s.sel = Selection::caret(Pos::body(new_start, 0));
    s.pending = None;
    s.goal_x = None;
    Ok(serde_json::json!({"block":new_start}))
}
