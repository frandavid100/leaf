//! Drawings (`\shp`, `\shpgrp` and Word 6's `\do`). Word describes a shape in `\shpinst`: its
//! place (`\shpleft`… in twips, against `\shpbx…`/`\shpby…` or the `posrelh`/`posrelv`
//! properties), its wrapping (`\shpwr`, `\shpwrk`, `\shpfblwtxt`), its `\sp` name/value
//! properties, a text box's text (`\shptxt`) and, in a group, its members; `\shprslt` holds a
//! copy for readers without shapes, which is skipped. The properties are those of a `.doc` file's
//! shapes, so `craft_doc_binary::art` makes the objects of both.

use craft_doc_binary::art::{self, Art, Drawn};
use craft_wordmodel::{Document, InlineObject, PartKind};

use super::model::{self, Img};
use super::reader::Reader;
use super::state::{Dest, MAX_NOTE_BLOCKS, Output};
use super::{FBlock, HashMap};

/// Most characters kept of a property's name, and of its value (a freeform's points).
const MAX_NAME: usize = 64;
const MAX_VALUE: usize = 1 << 20;
/// Deepest group in a group, and shape in a shape's text, read.
const MAX_DEPTH: usize = 16;

/// The horizontal and vertical frames of reference, as `posrelh` and `posrelv` number them.
const MARGIN: u16 = 0;
const PAGE: u16 = 1;
const TEXT: u16 = 2;

/// A shape read, to be drawn once the document it goes in is there.
#[derive(Default)]
pub(super) struct Drawing {
    art: Art,
    /// Its text, or none when it isn't a text box.
    text: Option<Vec<FBlock>>,
    picture: Option<Img>,
    fill_picture: Option<Img>,
    members: Vec<Drawing>,
    /// Left, top, right, bottom (twips).
    rect: [i32; 4],
    flags: u16,
    header: bool,
    /// In line with the text.
    inline: bool,
    hidden: bool,
    pub(super) link: Option<String>,
}

/// A `\shp`, `\shpgrp` or `\do` group being read, or a picture's `\picprop`.
#[derive(Default)]
pub(super) struct ShapeSt {
    /// The depths of the group, of its `\shpinst` and of the `\shptxt` being read.
    depth: usize,
    inst_depth: Option<usize>,
    txt_depth: Option<usize>,
    /// The output set aside while `\shptxt` is read.
    saved: Option<Box<Output>>,
    /// The shape was read from `\shpinst`: its `\shprslt` copy is skipped.
    read: bool,
    group: bool,
    /// The properties of a picture in the text.
    picture: bool,
    /// The page's background.
    background: bool,
    typed: bool,
    bx: Option<u16>,
    by: Option<u16>,
    bx_ignore: bool,
    by_ignore: bool,
    wr: Option<u16>,
    wrk: u16,
    behind: bool,
    /// The `\sn` and `\sv` of the property being read, and the picture that is its value.
    sn: String,
    sv: String,
    pict: Option<Img>,
    drawing: Drawing,
    old: Option<Box<OldDraw>>,
}

/// A Word 6 drawing (`\do`): the primitive being read.
#[derive(Default)]
struct OldDraw {
    /// Outer groups' members, while those of an inner one are read.
    groups: Vec<Drawing>,
    now: Option<Drawing>,
    points: Vec<[i32; 2]>,
    /// Joined end to start.
    closed: bool,
    fill: [i32; 3],
    line: [i32; 3],
    pattern: i32,
    /// After `\dpendgroup`: what follows is the group's.
    last: Option<Drawing>,
}

fn whole(text: &str) -> Option<i32> {
    text.trim().parse::<i64>().ok().and_then(|v| i32::try_from(v).ok())
}

impl Drawing {
    /// The shape for `doc`, which gets its text and pictures.
    fn into_art(self, doc: &mut Document) -> Art {
        let mut art = self.art;
        art.story = self.text.and_then(|blocks| {
            let blocks = model::part_blocks(doc, &blocks);
            doc.try_add_part(PartKind::TextBox, blocks).ok()
        });
        let mut media = |img: Option<Img>| img.map(|i| doc.add_media(i.data.to_vec(), &i.ext));
        (art.picture, art.fill_picture) = (media(self.picture), media(self.fill_picture));
        if art.members.is_some() {
            art.members = Some(self.members.into_iter().map(|m| m.into_art(doc)).collect());
        }
        art
    }

    /// The object of the document it is, if it is one.
    pub(super) fn object(self, doc: &mut Document) -> Option<InlineObject> {
        let (rect, flags, header, inline, hidden) = (self.rect, self.flags, self.header, self.inline, self.hidden);
        let art = self.into_art(doc);
        let Drawn::Object(mut object) = art::draw(doc, art, rect, flags, header) else { return None };
        if let Some(f) = object.float_mut() {
            if inline {
                *f = craft_wordmodel::para::Float { rot: f.rot, flip_h: f.flip_h, flip_v: f.flip_v, ..Default::default() };
            }
            f.hidden = hidden;
        }
        Some(*object)
    }

    pub(super) fn alt(&self) -> &str {
        self.art.alt()
    }

    /// The colour of the page it is the background of.
    pub(super) fn page_color(&self) -> Option<super::Rgb> {
        match self.art.fill()? {
            craft_wordmodel::fill::Fill::Solid { color, .. } => Some(color),
            _ => None,
        }
    }
}

impl ShapeSt {
    /// Sets the property just read.
    fn commit(&mut self) {
        let (name, value) = (std::mem::take(&mut self.sn), std::mem::take(&mut self.sv));
        let (name, pict, d) = (name.trim(), self.pict.take(), &mut self.drawing);
        let on = || whole(&value).map(|v| v != 0);
        let side = |rect: &mut Option<[i32; 4]>, i: usize| {
            if let (Some(v), Some(slot)) = (whole(&value), rect.get_or_insert([0; 4]).get_mut(i)) {
                *slot = v;
            }
        };
        match name {
            "shapeType" => {
                self.typed = true;
                d.art.shape_type = whole(&value).and_then(|v| u16::try_from(v).ok()).unwrap_or(1);
            }
            "pib" => d.picture = pict,
            "fillBlip" => d.fill_picture = pict,
            "fFlipH" | "fRelFlipH" => d.art.flip[0] = on() == Some(true),
            "fFlipV" | "fRelFlipV" => d.art.flip[1] = on() == Some(true),
            "relRotation" => d.art.set("rotation", &value),
            "relLeft" => side(&mut d.art.place, 0),
            "relTop" => side(&mut d.art.place, 1),
            "relRight" => side(&mut d.art.place, 2),
            "relBottom" => side(&mut d.art.place, 3),
            "groupLeft" => side(&mut d.art.space, 0),
            "groupTop" => side(&mut d.art.space, 1),
            "groupRight" => side(&mut d.art.space, 2),
            "groupBottom" => side(&mut d.art.space, 3),
            "fPseudoInline" => d.inline = on() == Some(true),
            "fHidden" => d.hidden = on() == Some(true),
            "pihlShape" => d.link = model::kept_link(value.trim()).map(|l| l.to_string()).filter(|l| !l.is_empty()),
            _ => d.art.set(name, &value),
        }
    }

    /// Everything of it was read: how it is anchored and wrapped, as a `.doc` file's `Spa` says it.
    fn finish(&mut self) {
        let wr = self.wr.unwrap_or(3);
        let behind = u16::from(self.behind);
        self.drawing.flags = self.bx.unwrap_or(TEXT) << 1 | self.by.unwrap_or(TEXT) << 3 | (wr & 15) << 5 | (self.wrk & 15) << 9 | behind << 14;
        // `\shpbxignore` and `\shpbyignore` leave the anchor to the properties.
        if let Some(bx) = self.bx.filter(|_| !self.bx_ignore) {
            self.drawing.art.set("posrelh", &bx.to_string());
        }
        if let Some(by) = self.by.filter(|_| !self.by_ignore) {
            self.drawing.art.set("posrelv", &by.to_string());
        }
        self.drawing.art.members = self.group.then(Vec::new);
        self.read = true;
    }
}

impl OldDraw {
    /// The primitive read is complete: to its group, or the whole drawing.
    fn end(&mut self) {
        let Some(mut d) = self.now.take() else { return };
        let (w, h) = (d.rect[2], d.rect[3]);
        let points = std::mem::take(&mut self.points);
        let color = |[r, g, b]: [i32; 3]| (r.clamp(0, 255) | g.clamp(0, 255) << 8 | b.clamp(0, 255) << 16).to_string();
        d.art.set("lineColor", &color(self.line));
        d.art.set("fillColor", &color(self.fill));
        // Pattern 0 lets what is behind through.
        d.art.set("fFilled", if self.pattern == 0 { "0" } else { "1" });
        match (d.art.shape_type, points.as_slice()) {
            (20, [a, b, ..]) => {
                let (x, y) = (d.rect[0], d.rect[1]);
                d.art.flip = [b[0] < a[0], b[1] < a[1]];
                let (x, y) = (x.saturating_add(a[0].min(b[0])), y.saturating_add(a[1].min(b[1])));
                d.rect = [x, y, x.saturating_add(a[0].abs_diff(b[0]) as i32), y.saturating_add(a[1].abs_diff(b[1]) as i32)];
            }
            (0, all) => {
                d.art.set("geoRight", &w.max(1).to_string());
                d.art.set("geoBottom", &h.max(1).to_string());
                d.art.set("shapePath", if self.closed { "1" } else { "0" });
                let list: String = all.iter().map(|[x, y]| format!(";({x},{y})")).collect();
                d.art.set("pVertices", &format!("8;{}{list}", all.len()));
                d.rect = [d.rect[0], d.rect[1], d.rect[0].saturating_add(w), d.rect[1].saturating_add(h)];
            }
            _ => d.rect = [d.rect[0], d.rect[1], d.rect[0].saturating_add(w), d.rect[1].saturating_add(h)],
        }
        (self.closed, self.pattern, self.fill, self.line) = (false, 0, [255; 3], [0; 3]);
        self.put(d);
    }

    fn put(&mut self, mut d: Drawing) {
        match self.groups.last_mut() {
            Some(g) => {
                d.art.place = Some(d.rect);
                g.members.push(d);
            }
            None => self.last = Some(d),
        }
    }

    fn start(&mut self, shape_type: u16) {
        self.end();
        self.last = None;
        (self.fill, self.pattern) = ([255; 3], 0);
        self.now = Some(Drawing { art: Art::new(shape_type), ..Default::default() });
    }

    fn word(&mut self, w: &str, v: i32) {
        match w {
            "dptxbx" => self.start(202),
            "dprect" => self.start(1),
            "dpellipse" => self.start(3),
            "dpline" => self.start(20),
            "dppolyline" => self.start(0),
            "dparc" => self.start(19),
            "dpcallout" => self.start(0),
            "dppolygon" => {
                if self.now.as_ref().is_none_or(|d| d.art.shape_type != 0) {
                    self.start(0);
                }
                self.closed = true;
            }
            "dproundr" => {
                if let Some(d) = self.now.as_mut().filter(|d| d.art.shape_type == 1) {
                    d.art.shape_type = 2;
                }
            }
            "dpgroup" if self.groups.len() < MAX_DEPTH => {
                self.end();
                self.groups.push(Drawing { art: Art::group(), ..Default::default() });
            }
            "dpendgroup" => {
                self.end();
                if let Some(mut g) = self.groups.pop() {
                    // The room its members take.
                    let edge = |i: usize, far: bool| {
                        let all = g.members.iter().filter_map(|m| m.rect.get(i).copied());
                        if far { all.max() } else { all.min() }.unwrap_or(0)
                    };
                    g.rect = [edge(0, false), edge(1, false), edge(2, true), edge(3, true)];
                    g.art.space = Some(g.rect);
                    self.put(g);
                }
            }
            "dpfillfgcr" => self.fill[0] = v,
            "dpfillfgcg" => self.fill[1] = v,
            "dpfillfgcb" => self.fill[2] = v,
            "dpfillpat" => self.pattern = v,
            "dplinecor" => self.line[0] = v,
            "dplinecog" => self.line[1] = v,
            "dplinecob" => self.line[2] = v,
            "dpptx" => self.points.push([v, 0]),
            "dppty" => {
                if let Some(p) = self.points.last_mut() {
                    p[1] = v;
                }
            }
            _ => {
                // A group's own place is its members'.
                let Some(d) = self.now.as_mut() else { return };
                match w {
                    "dpx" => d.rect[0] = v,
                    "dpy" => d.rect[1] = v,
                    "dpxsize" => d.rect[2] = v,
                    "dpysize" => d.rect[3] = v,
                    "dplinew" => d.art.set("lineWidth", &i64::from(v).saturating_mul(635).to_string()),
                    "dplinehollow" => d.art.set("fLine", "0"),
                    "dplinedash" => d.art.set("lineDashing", "6"),
                    "dplinedot" => d.art.set("lineDashing", "5"),
                    "dplinedado" => d.art.set("lineDashing", "8"),
                    "dplinedadodo" => d.art.set("lineDashing", "4"),
                    "dpastarthol" | "dpastartsol" => d.art.set("lineStartArrowhead", "1"),
                    "dpaendhol" | "dpaendsol" => d.art.set("lineEndArrowhead", "1"),
                    "dpshadow" => d.art.set("fShadow", "1"),
                    "dptxbtlr" => d.art.set("txflTextFlow", "2"),
                    "dptxtbrl" | "dptxtbrlv" => d.art.set("txflTextFlow", "3"),
                    _ => {}
                }
            }
        }
    }
}

impl Reader {
    /// A shape word, read here when it is one: true then.
    pub(super) fn shape_word(&mut self, w: &str, p: Option<i32>, first_in_group: bool) -> bool {
        match self.st.dest {
            Dest::ShpInst => {
                self.shape_inst_word(w, p, first_in_group);
                true
            }
            // A picture is the value of its property, and so is where a link leads.
            Dest::ShpSv if w == "pict" => {
                self.pict_in_shape = true;
                false
            }
            Dest::ShpSv if matches!(w, "hl" | "hlsrc") => true,
            Dest::ShpSn | Dest::ShpSv if matches!(w, "u" | "uc") => false,
            Dest::ShpSn | Dest::ShpSv => {
                if first_in_group {
                    self.st.dest = Dest::Skip;
                }
                true
            }
            Dest::Pict if w == "picprop" && self.marks_on => {
                let depth = self.depth();
                self.shapes.push(ShapeSt { depth, inst_depth: Some(depth), picture: true, ..Default::default() });
                self.st.dest = Dest::ShpInst;
                true
            }
            Dest::Body => self.shape_body_word(w),
            _ => false,
        }
    }

    fn start_shape(&mut self, group: bool) {
        if self.shapes.len() >= MAX_DEPTH {
            self.st.dest = Dest::Skip;
            return;
        }
        let background = std::mem::take(&mut self.st.background);
        self.shapes.push(ShapeSt { depth: self.depth(), group, background, ..Default::default() });
    }

    fn shape_body_word(&mut self, w: &str) -> bool {
        if !self.marks_on || self.overflow > 0 {
            return false;
        }
        let depth = self.depth();
        match w {
            "background" => {
                self.st.background = true;
                true
            }
            "shp" | "shpgrp" => {
                self.start_shape(w == "shpgrp");
                true
            }
            "do" => {
                self.start_shape(false);
                if let Some(s) = self.shapes.last_mut().filter(|s| s.depth == depth) {
                    s.inst_depth = Some(depth);
                    s.old = Some(Box::new(OldDraw { fill: [255; 3], ..Default::default() }));
                    self.st.dest = Dest::ShpInst;
                }
                true
            }
            "shpinst" => match self.shapes.last_mut() {
                Some(s) if s.inst_depth.is_none() && depth == s.depth + 1 => {
                    s.inst_depth = Some(depth);
                    self.st.dest = Dest::ShpInst;
                    true
                }
                _ => false,
            },
            "shprslt" if self.shapes.last().is_some_and(|s| s.read && depth == s.depth + 1) => {
                self.st.dest = Dest::Skip;
                true
            }
            _ => false,
        }
    }

    fn shape_inst_word(&mut self, w: &str, p: Option<i32>, first_in_group: bool) {
        let depth = self.depth();
        let pv = p.unwrap_or(0);
        let small = u16::try_from(pv).unwrap_or(0);
        // A group's members.
        if matches!(w, "shp" | "shpgrp") && first_in_group && self.shapes.last().is_some_and(|s| s.group) {
            self.st.dest = Dest::Body;
            return self.start_shape(w == "shpgrp");
        }
        let Some(s) = self.shapes.last_mut() else {
            self.st.dest = Dest::Skip;
            return;
        };
        let rect = &mut s.drawing.rect;
        match w {
            "shpleft" => rect[0] = pv,
            "shptop" => rect[1] = pv,
            "shpright" => rect[2] = pv,
            "shpbottom" => rect[3] = pv,
            "shpbxpage" | "dobxpage" => s.bx = Some(PAGE),
            "shpbxmargin" | "dobxmargin" => s.bx = Some(MARGIN),
            "shpbxcolumn" | "dobxcolumn" => s.bx = Some(TEXT),
            "shpbxignore" => s.bx_ignore = true,
            "shpbypage" | "dobypage" => s.by = Some(PAGE),
            "shpbymargin" | "dobymargin" => s.by = Some(MARGIN),
            "shpbypara" | "dobypara" => s.by = Some(TEXT),
            "shpbyignore" => s.by_ignore = true,
            "shpwr" => s.wr = Some(small),
            "shpwrk" => s.wrk = small,
            "shpz" => s.drawing.art.z = u32::try_from(pv).unwrap_or(0).saturating_add(1),
            // Word 6 says how high a drawing is, those behind the text from 0.
            "dodhgt" => {
                s.drawing.art.z = u32::try_from(pv).unwrap_or(0);
                s.behind = pv < 8192;
            }
            "shpfblwtxt" => s.behind = p != Some(0),
            "sp" | "picprop" => {}
            "sn" => {
                s.sn.clear();
                self.st.dest = Dest::ShpSn;
            }
            "sv" => {
                s.sv.clear();
                self.st.dest = Dest::ShpSv;
            }
            "shptxt" | "dptxbxtext" if s.saved.is_none() && s.txt_depth.is_none() && !s.picture => {
                s.txt_depth = Some(depth);
                let saved = self.swap_output(Output::default());
                if let Some(s) = self.shapes.last_mut() {
                    s.saved = Some(Box::new(saved));
                }
                self.st.dest = Dest::Body;
                (self.st.intbl, self.st.itap) = (false, 1);
            }
            _ if s.old.is_some() => {
                if let Some(old) = s.old.as_deref_mut() {
                    old.word(w, pv);
                }
            }
            _ if first_in_group => self.st.dest = Dest::Skip,
            _ => {}
        }
    }

    /// `\defshp` in a picture's `\picprop`: the picture is the one Word writes of a shape for
    /// readers without shapes.
    pub(super) fn note_defshp(&mut self, w: &str) {
        if w == "defshp" && self.pict_depth.is_some() {
            self.pict_defshp = true;
        }
    }

    /// Text of a property's name or value.
    pub(super) fn shape_text(&mut self, t: &str) {
        let name = self.st.dest == Dest::ShpSn;
        if let Some(s) = self.shapes.last_mut() {
            let (into, most) = if name { (&mut s.sn, MAX_NAME) } else { (&mut s.sv, MAX_VALUE) };
            for c in t.chars() {
                if into.len() >= most {
                    break;
                }
                into.push(c);
            }
        }
    }

    /// A picture read as the value of a shape's property.
    pub(super) fn shape_picture(&mut self, img: Option<Img>) {
        if let Some(s) = self.shapes.last_mut() {
            s.pict = img;
        }
    }

    /// Whether a text box's text is being read.
    pub(super) fn in_shape_text(&self) -> bool {
        self.shapes.iter().any(|s| s.saved.is_some())
    }

    /// Whether the group at the current depth is the `\shptxt` being read.
    pub(super) fn closes_shape_text(&self) -> bool {
        self.shapes.last().is_some_and(|s| s.txt_depth == Some(self.depth()))
    }

    /// Whether the group at the current depth is the shape's `\shpinst`.
    pub(super) fn closes_shape_inst(&self) -> bool {
        self.shapes.last().is_some_and(|s| s.inst_depth == Some(self.depth()))
    }

    /// `\shppict`: note where its group is, so a picture in it counts as standing in its place.
    pub(super) fn shppict_word(&mut self, w: &str) -> bool {
        if w != "shppict" {
            return false;
        }
        self.shppict_at = Some(self.depth());
        true
    }

    /// Whether the `\pict` just opened is right after a shape read, in the same group (a
    /// `\*\shppict` around it is transparent): it may be the shape's copy.
    pub(super) fn pict_follows_shape(&mut self) -> bool {
        let depth = self.depth();
        let at = if self.shppict_at.is_some_and(|s| s.saturating_add(1) == depth) { depth.saturating_sub(1) } else { depth };
        self.shape_read_at.take().is_some_and(|d| d.saturating_add(1) == at)
    }

    /// After a group closed: the shape whose group it was is done.
    pub(super) fn after_shape_group(&mut self) {
        if self.shppict_at.is_some_and(|d| self.depth() < d) {
            self.shppict_at = None;
        }
        if self.shape_read_at.is_some_and(|d| self.depth() < d) {
            self.shape_read_at = None;
        }
        if self.shapes.last().is_some_and(|s| self.depth() < s.depth) {
            self.end_shape();
        }
    }

    /// The shape being read ends: it goes in its group, or in the paragraph.
    pub(super) fn end_shape(&mut self) {
        self.end_shape_text();
        let Some(s) = self.shapes.pop() else { return };
        if s.picture {
            self.pict_art = s.read.then_some(s.drawing);
            return;
        }
        let member = self.shapes.last().is_some_and(|parent| parent.group && !parent.read && parent.saved.is_none());
        if !member {
            // Only a shape read has its picture skipped: one that wasn't keeps the next picture.
            self.shape_read_at = s.read.then_some(self.depth());
        }
        if !s.read {
            self.more.left.shapes += 1;
            return;
        }
        if member {
            if let Some(parent) = self.shapes.last_mut() {
                parent.drawing.members.push(s.drawing);
            }
        } else if s.background {
            self.page_color = s.drawing.page_color();
        } else {
            let drawing = Drawing { header: self.hf.is_some(), hidden: s.drawing.hidden || self.st.hidden, ..s.drawing };
            let fmt = self.text_fmt();
            self.push_mark('D', self.drawings.len() as i64, fmt);
            self.drawings.push(Some(drawing));
        }
    }

    /// The `\shptxt` group closed (or the file ended in it): keep its text for the shape and go
    /// back to the output it was read from.
    pub(super) fn end_shape_text(&mut self) {
        let Some(saved) = self.shapes.last_mut().and_then(|s| {
            s.txt_depth = None;
            s.saved.take()
        }) else {
            return;
        };
        if self.para_has || !self.para.inlines.is_empty() {
            self.end_para(false);
        }
        self.close_table();
        let mut inner = self.swap_output(*saved);
        inner.body.truncate(MAX_NOTE_BLOCKS);
        if let Some(s) = self.shapes.last_mut() {
            let into = match s.old.as_deref_mut() {
                Some(old) => old.now.as_mut(),
                None => Some(&mut s.drawing),
            };
            if let Some(d) = into {
                d.text = Some(inner.body);
            }
        }
    }

    /// A `\sv` group closed: the property it gives.
    pub(super) fn commit_shape_prop(&mut self) {
        if let Some(s) = self.shapes.last_mut() {
            s.commit();
        }
    }

    /// The `\shpinst` group closed: the shape was read, and its `\shprslt` copy will be skipped.
    pub(super) fn finish_shape(&mut self) {
        self.end_shape_text();
        let Some(s) = self.shapes.last_mut() else { return };
        if let Some(mut old) = s.old.take() {
            old.end();
            while !old.groups.is_empty() {
                old.word("dpendgroup", 0);
            }
            let Some(mut d) = old.last.take() else { return };
            // Word 6 draws over the text, or under it.
            (s.wr, s.typed) = (Some(3), true);
            s.group = d.art.members.is_some();
            d.art.z = s.drawing.art.z;
            s.drawing = d;
        }
        // The copy is read of a shape that doesn't say what it is, or can't be drawn.
        let known = s.typed && (s.drawing.picture.is_some() || s.drawing.art.is_known());
        if known || s.group || s.picture {
            s.finish();
        }
    }
}

/// The objects of the drawings read, and where the links of some lead, in place of their marks.
pub(super) fn objects(doc: &mut Document, drawings: Vec<Option<Drawing>>, left: &mut super::Unread) -> HashMap<i64, (InlineObject, Option<String>)> {
    let each = drawings.into_iter().enumerate();
    each.filter_map(|(i, d)| {
        let mut d = d?;
        let link = d.link.take();
        let object = d.object(doc);
        left.shapes += usize::from(object.is_none());
        Some((i as i64, (object?, link)))
    })
    .collect()
}
