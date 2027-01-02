//! Leaf: the lists of a file as the document's own, with all their levels say: where a number
//! starts, what stands before and after it, its formatting and its place. The list table of Word
//! 97 and later (`\listtable`, `\listoverridetable`), and the numbering each paragraph described
//! itself in Word 6 and 95 (`\pn`).

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use craft_wordmodel::numbering::{AbstractNum, Level, LevelSuffix, Num, Numbering};
use craft_wordmodel::props::NumRef;
use craft_wordmodel::section::NumFormat;

use super::reader::Reader;
use super::state::{Dest, ListLevel};
use super::{Align, model};

/// The list of a paragraph until the lists have their ids: this and its `\ls`.
pub(super) const NUM_LABEL: u32 = 0x4000_0000;
/// This and its place in [`ListSet::olds`], for one of Word 6 or 95.
const OLD_LABEL: u32 = 0x6000_0000;
/// Most of those read.
const MAX_OLD: usize = 20_000;

/// A level another list changes (`\lfolevel`): the number it starts with, or all of it.
#[derive(Clone, Default)]
struct Changed {
    start: Option<u32>,
    whole: bool,
    level: Option<ListLevel>,
}

/// What the lists of the file say besides their levels.
#[derive(Default)]
pub(super) struct ListSet {
    changed: Vec<Changed>,
    changes: HashMap<i32, Vec<Changed>>,
    used: BTreeSet<i32>,
    /// The numbering of Word 6 and 95 being read, the number shown, and the lists made of it.
    pn: Pn,
    shown: String,
    olds: Vec<OldList>,
    last: Option<(u64, usize)>,
}

/// The numbering a paragraph of Word 6 or 95 describes (`\pn`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Pn {
    /// 0 for a bullet, 10 for plain numbers, 1 to 9 for an outline's level.
    level: Option<u8>,
    format: NumFormat,
    start: u32,
    before: String,
    after: String,
    font: Option<i32>,
    size: Option<i32>,
    bold: Option<bool>,
    italic: Option<bool>,
    indent: i32,
    space: i32,
    hang: bool,
    /// The levels above are in its number.
    above: bool,
    right: bool,
    centre: bool,
}

#[derive(Default)]
struct OldList {
    levels: [Option<Arc<Pn>>; 9],
    starts: [u32; 9],
}

impl Reader {
    /// Another word of the lists' table or their overrides: a level's or its number's.
    pub(super) fn level_word(&mut self, word: &str, param: Option<i32>) {
        let v = param.unwrap_or(0);
        match word {
            "listoverride" => self.list_set.changed.clear(),
            "lfolevel" if self.list_set.changed.len() < 9 => {
                self.list_cur.clear();
                self.list_set.changed.push(Changed::default());
            }
            "listoverridestartat" => {
                if let Some(c) = self.list_set.changed.last_mut() {
                    c.start = Some(1);
                }
            }
            "listoverrideformat" => {
                if let Some(c) = self.list_set.changed.last_mut() {
                    c.whole = v != 0 || param.is_none();
                }
            }
            "levelstartat" if self.st.dest == Dest::ListOverride && self.list_cur.is_empty() => {
                if let Some(c) = self.list_set.changed.last_mut()
                    && let Some(s) = c.start.as_mut()
                {
                    *s = v.clamp(0, 32_767) as u32;
                }
            }
            _ => {
                let Some(mut level) = self.list_cur.pop() else { return };
                match word {
                    "leveljc" | "leveljcn" => level.align = [Align::Left, Align::Center, Align::Right][v.clamp(0, 2) as usize],
                    "levelfollow" => level.follow = [LevelSuffix::Tab, LevelSuffix::Space, LevelSuffix::Nothing][v.clamp(0, 2) as usize],
                    "levellegal" => level.legal = v != 0,
                    "levelnorestart" => level.goes_on = v != 0,
                    "levelold" => level.old = v != 0,
                    "levelindent" => level.width[0] = v,
                    "levelspace" => level.width[1] = v,
                    _ if super::styles::is_format_word(word) => {
                        let mut st = std::mem::take(&mut level.st);
                        self.format_apart(&mut st, word, param);
                        level.st = st;
                    }
                    _ => {}
                }
                self.list_cur.push(level);
            }
        }
        if self.st.dest == Dest::ListOverride
            && let (Some(c), Some(l)) = (self.list_set.changed.last_mut(), self.list_cur.last())
            && c.whole
        {
            // The text of the level follows its words, so the last copy is the one that counts.
            c.level = Some(l.clone());
        }
    }

    /// The end of a level's text.
    pub(super) fn end_level_text(&mut self) {
        if let (Some(c), Some(l)) = (self.list_set.changed.last_mut(), self.list_cur.last())
            && c.whole
        {
            c.level = Some(l.clone());
        }
    }

    /// The end of the override `ls`.
    pub(super) fn end_override(&mut self, ls: i32) {
        let changed = std::mem::take(&mut self.list_set.changed);
        if changed.iter().any(|c| c.start.is_some() || c.level.is_some()) && self.list_set.changes.len() < 4096 {
            self.list_set.changes.insert(ls, changed);
        }
    }

    /// The list and the level of text in list `ls`, when the file describes it.
    pub(super) fn list_ref(&self, ls: i32, level: u8) -> Option<NumRef> {
        self.overrides.get(&ls).filter(|id| self.lists.contains_key(id))?;
        Some(NumRef { num: NUM_LABEL | u32::try_from(ls).ok().filter(|n| *n < OLD_LABEL - NUM_LABEL)?, level: level.min(8) })
    }

    /// The list of the paragraph that ends, as the text says it.
    pub(super) fn note_list(&mut self) -> Option<NumRef> {
        if let Some(ls) = self.st.ls {
            self.list_set.used.insert(ls);
            return None;
        }
        let pn = self.st.pn.clone();
        let shown = std::mem::take(&mut self.list_set.shown);
        self.old_list(&pn?, &shown)
    }

    fn old_list(&mut self, pn: &Arc<Pn>, shown: &str) -> Option<NumRef> {
        let level = match pn.level? {
            l @ 1..=9 => usize::from(l - 1),
            _ => 0,
        };
        let outline = matches!(pn.level, Some(1..=9));
        let seq = self.para_seq;
        let set = &mut self.list_set;
        // It goes on with the list before it: right after it, or the same outline. A bullet has
        // no number to start.
        let same = |l: &OldList| l.levels[level].as_ref().is_none_or(|p| *p == *pn);
        let goes_on = match set.last {
            Some((at, i)) if outline || at + 1 == seq => set.olds.get(i).filter(|l| same(l) && (outline || l.levels[level].is_some())).map(|_| i),
            _ => None,
        };
        let goes_on = goes_on.or_else(|| {
            let bullet = pn.format == NumFormat::Bullet;
            bullet.then(|| set.olds.iter().position(|l| l.levels[level].as_ref().is_some_and(|p| *p == *pn))).flatten()
        });
        let i = match goes_on {
            Some(i) => i,
            None if set.olds.len() < MAX_OLD => {
                set.olds.push(OldList::default());
                set.olds.len() - 1
            }
            None => set.olds.len() - 1,
        };
        if let Some(l) = set.olds.get_mut(i)
            && l.levels[level].is_none()
        {
            // The number it shows, which says where it goes on from.
            let digits: String = shown.chars().rev().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
            let number = digits.chars().rev().collect::<String>().parse().ok().filter(|n| *n <= 32_767 && pn.format == NumFormat::Decimal);
            l.starts[level] = number.unwrap_or(pn.start);
            l.levels[level] = Some(pn.clone());
        }
        set.last = Some((seq, i));
        Some(NumRef { num: OLD_LABEL | i as u32, level: level as u8 })
    }

    /// A word of `\pn`.
    pub(super) fn pn_word(&mut self, word: &str, param: Option<i32>) {
        let v = param.unwrap_or(0);
        let on = param != Some(0);
        let pn = &mut self.list_set.pn;
        match word {
            "pnlvlblt" => (pn.level, pn.format) = (Some(0), NumFormat::Bullet),
            "pnlvlbody" => pn.level = Some(10),
            "pnlvl" => pn.level = Some(v.clamp(1, 9) as u8),
            "pnlvlcont" => pn.level = None,
            "pndec" => pn.format = NumFormat::Decimal,
            "pncard" => pn.format = NumFormat::CardinalText,
            "pnord" => pn.format = NumFormat::Ordinal,
            "pnordt" => pn.format = NumFormat::OrdinalText,
            "pnucltr" => pn.format = NumFormat::UpperLetter,
            "pnlcltr" => pn.format = NumFormat::LowerLetter,
            "pnucrm" => pn.format = NumFormat::UpperRoman,
            "pnlcrm" => pn.format = NumFormat::LowerRoman,
            "pnstart" => pn.start = v.clamp(0, 32_767) as u32,
            "pnindent" => pn.indent = v.clamp(0, 31_680),
            "pnsp" => pn.space = v.clamp(0, 31_680),
            "pnhang" => pn.hang = true,
            "pnprev" => pn.above = on,
            "pnqr" => pn.right = true,
            "pnqc" => pn.centre = true,
            "pnf" => pn.font = Some(v),
            "pnfs" => pn.size = Some(v),
            "pnb" => pn.bold = Some(on),
            "pni" => pn.italic = Some(on),
            _ => {}
        }
    }

    pub(super) fn start_pn(&mut self) {
        self.list_set.pn = Pn { start: 1, format: NumFormat::None, ..Pn::default() };
    }

    pub(super) fn end_pn(&mut self) -> Arc<Pn> {
        let mut pn = std::mem::take(&mut self.list_set.pn);
        if pn.format == NumFormat::None && pn.before.is_empty() && pn.after.is_empty() {
            pn.level = None;
        }
        Arc::new(pn)
    }

    pub(super) fn pn_text(&mut self, s: &str) {
        let pn = match self.st.dest {
            Dest::PnBefore => &mut self.list_set.pn.before,
            Dest::PnAfter => &mut self.list_set.pn.after,
            _ => &mut self.list_set.shown,
        };
        if pn.len() < 128 {
            pn.extend(s.chars().filter(|c| !c.is_control()));
        }
    }

    pub(super) fn start_shown(&mut self) {
        self.list_set.shown.clear();
    }

    /// The lists its text uses, and the id in the document of each label.
    pub(super) fn numbering(&self, out: &mut Numbering) -> HashMap<u32, u32> {
        let mut used = self.list_set.used.clone();
        self.sheet_lists(&mut used);
        let mut ids = HashMap::new();
        let mut made: HashMap<i32, u32> = HashMap::new();
        let mut next = out.nums.iter().map(|n| n.id).max().unwrap_or(0) + 1;
        let mut abstracts = out.abstracts.iter().map(|a| a.id + 1).max().unwrap_or(0);
        let mut num = |out: &mut Numbering, label: u32, abstract_id: u32, start_overrides: Vec<(u8, u32)>| {
            out.nums.push(Num { id: next, abstract_id, start_overrides, ..Num::default() });
            ids.insert(label, next);
            next += 1;
        };
        for ls in used {
            let Some(label) = self.list_ref(ls, 0).map(|n| n.num) else { continue };
            let Some(list) = self.overrides.get(&ls) else { continue };
            let Some(levels) = self.lists.get(list) else { continue };
            let changes = self.list_set.changes.get(&ls).map(Vec::as_slice).unwrap_or_default();
            // Levels of its own make it a list of its own.
            let own = changes.iter().any(|c| c.level.is_some());
            let id = match made.get(list).filter(|_| !own) {
                Some(id) => *id,
                None => {
                    let of = |i: usize| changes.get(i).and_then(|c| c.level.as_ref()).or_else(|| levels.get(i)).map(model_level);
                    let count = levels.len().max(changes.len()).clamp(1, 9);
                    let levels = (0..count).map(|i| of(i).unwrap_or_default()).collect();
                    let id = abstracts;
                    abstracts += 1;
                    out.abstracts.push(AbstractNum { id, levels, ..AbstractNum::default() });
                    if !own {
                        made.insert(*list, id);
                    }
                    id
                }
            };
            let starts = changes.iter().enumerate().filter_map(|(i, c)| Some((i as u8, c.start.map(|s| c.level.as_ref().map_or(s, |l| l.start))?))).collect();
            num(out, label, id, starts);
        }
        for (i, l) in self.list_set.olds.iter().enumerate() {
            let levels = (0..9).map(|k| self.old_level(l, k)).collect();
            let id = abstracts;
            abstracts += 1;
            out.abstracts.push(AbstractNum { id, levels, ..AbstractNum::default() });
            num(out, OLD_LABEL | i as u32, id, Vec::new());
        }
        ids
    }

    fn old_level(&self, list: &OldList, k: usize) -> Level {
        let Some(pn) = &list.levels[k] else {
            return Level { format: NumFormat::None, text: String::new(), indent: 0.0, hanging: 0.0, unsaid: [true; 2], ..Level::default() };
        };
        let twips = |v: i32| v as f32 / 20.0;
        let mut text = String::new();
        if pn.format == NumFormat::Bullet {
            text.clone_from(&pn.before);
            text.push_str(&pn.after);
        } else {
            let from = if pn.above { 0 } else { k };
            for (i, l) in list.levels.iter().enumerate().take(k + 1).skip(from) {
                if let Some(l) = l {
                    text.push_str(&format!("{}%{}{}", l.before, i + 1, l.after));
                }
            }
        }
        let font = pn.font.and_then(|f| self.fonts.get(&f)).map(|f| f.to_string());
        if pn.format == NumFormat::Bullet {
            text = own_characters(&text, font.as_deref());
        }
        Level {
            start: list.starts[k].max(u32::from(pn.start != 0)),
            format: pn.format,
            text,
            align: if pn.right { Align::Right } else if pn.centre { Align::Center } else { Align::Left },
            indent: 0.0,
            hanging: 0.0,
            unsaid: [true; 2],
            suffix: LevelSuffix::Nothing,
            legacy: Some([twips(pn.indent), twips(pn.space)]),
            chr: craft_wordmodel::CharProps {
                font,
                size: pn.size.filter(|s| *s > 0).map(|s| (s as f32 / 2.0).clamp(1.0, 1638.0)),
                bold: pn.bold,
                italic: pn.italic,
                ..Default::default()
            },
            ..Level::default()
        }
    }
}

/// The document's level of a list table's.
fn model_level(l: &ListLevel) -> Level {
    let chr = model::char_props(&l.st.fmt);
    let mut text = l.word_text();
    if l.format == NumFormat::Bullet {
        text = own_characters(&text, chr.font.as_deref());
        if text.is_empty() {
            text.push('\u{2022}');
        }
    }
    let points = super::looks::points;
    Level {
        start: l.start,
        format: l.format,
        text,
        align: l.align,
        indent: l.st.li.map_or(0.0, points),
        hanging: l.st.fi.map_or(0.0, |v| -points(v)),
        unsaid: [l.st.li.is_none(), l.st.fi.is_none()],
        tab: l.st.px.as_ref().and_then(|p| p.tabs.as_ref()).and_then(|t| t.first()).map(|t| t.pos),
        suffix: l.follow,
        legacy: l.old.then(|| l.width.map(|v| points(v).max(0.0))),
        legal: l.legal,
        restart: !l.goes_on,
        chr,
        ..Level::default()
    }
}

/// A bullet of a font of symbols as its own character, which files also give as the letter in its
/// place.
fn own_characters(text: &str, font: Option<&str>) -> String {
    let symbols = font.is_some_and(|f| {
        let f = f.to_ascii_lowercase();
        ["symbol", "wingdings", "webdings", "monotype sorts", "zapfdingbats"].iter().any(|s| f.starts_with(s))
    });
    if !symbols {
        return text.to_string();
    }
    let of = |c: char| {
        let code = match u32::from(c) {
            n @ 0x20..=0xFF => Some(n),
            _ => {
                let mut b = [0; 4];
                let (bytes, _, bad) = encoding_rs::WINDOWS_1252.encode(c.encode_utf8(&mut b));
                bytes.first().filter(|_| !bad).map(|b| u32::from(*b))
            }
        };
        code.and_then(|n| char::from_u32(0xF000 + n)).unwrap_or(c)
    };
    text.chars().map(of).collect()
}
