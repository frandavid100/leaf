use super::{
    Anchor, Arc, CharProps, El, Float, FloatAlign, InlineObject, LineDash, MAX_STORY_DEPTH, MAX_VML_GROUP_DEPTH, MsoShape, Painted, Paragraph,
    PartKind, Reader, Rels, Rgb, Shadow, ShapeEffects, ShapeExtra, ShapeKind, StoryCtx, TextColor, TextWarp, Wrap, int, measure, mso_kind, mso_shape,
    para_block, vml_color, vml_fill, vml_fraction,
};
use crate::units::measure_to;

#[derive(Clone, Copy)]
struct VmlGroupSpace {
    origin: (f32, f32),
    scale: (f32, f32),
    depth: usize,
}

/// Borrowed templates for one picture. Build once so repeated missing IDs do not
/// rescan the picture's groups. Direct definitions keep their existing priority.
struct VmlLinks<'a> {
    pict: &'a El,
    templates: std::collections::HashMap<&'a str, Option<&'a str>>,
    member_links: bool,
}

impl<'a> VmlLinks<'a> {
    fn new(pict: &'a El, member_links: bool) -> Self {
        let mut links = Self { pict, templates: Default::default(), member_links };
        links.definitions(pict);
        for group in pict.els().filter(|e| e.name == "v:group") {
            links.group(group, 0);
        }
        links
    }

    fn definitions(&mut self, parent: &'a El) {
        for template in parent.els().filter(|e| e.name == "v:shapetype") {
            if let Some(id) = template.attr("id") {
                self.templates.entry(id).or_insert_with(|| template.attr("href"));
            }
        }
    }

    fn group(&mut self, group: &'a El, depth: usize) {
        self.definitions(group);
        if depth < MAX_VML_GROUP_DEPTH {
            for nested in group.els().filter(|e| e.name == "v:group") {
                self.group(nested, depth + 1);
            }
        }
    }

    fn target(&self, shape: &'a El) -> Option<&'a str> {
        shape
            .attr("href")
            .or_else(|| {
                let id = shape.attr("type")?.trim().trim_start_matches('#');
                self.templates.get(id).copied().flatten()
            })
            .map(str::trim)
            .filter(|target| !target.is_empty())
    }

    fn keep(&self, reader: &mut Reader<'_>, shape: &'a El) -> Option<String> {
        if !self.member_links {
            return None;
        }
        self.target(shape).and_then(|target| reader.keep_drawing_link(target))
    }
}

impl Reader<'_> {
    /// Every legacy VML drawing in one `w:pict`, in document order: a `w:pict` may hold any
    /// number of shapes (ECMA-376 Part 4, VML), and each one is its own object. A `v:group`
    /// becomes an [`InlineObject::Group`].
    pub(super) fn read_vml_all<'a>(&mut self, sc: &mut StoryCtx, pict: &'a El, rels: &Rels) -> Vec<(InlineObject, Option<&'a str>)> {
        self.vml_objects(sc, pict, rels, craft_wordmodel::para::MAX_GROUP_CHILDREN, true)
    }

    fn vml_objects<'a>(
        &mut self,
        sc: &mut StoryCtx,
        pict: &'a El,
        rels: &Rels,
        limit: usize,
        member_links: bool,
    ) -> Vec<(InlineObject, Option<&'a str>)> {
        let links = VmlLinks::new(pict, member_links);
        let mut out = Vec::new();
        for e in pict.els().filter(|e| e.name.starts_with("v:") && e.local() != "shapetype") {
            if out.len() >= limit {
                break;
            }
            if sc.in_hf
                && let Some(wm) = vml_watermark(e)
            {
                // The document's watermark (the first one found); drawn on every page, not as
                // a shape, so it is not one of the objects this picture contributes.
                self.doc.settings.watermark.get_or_insert(wm);
                continue;
            }
            let o = if e.local() == "group" { self.read_vml_group(sc, &links, e, rels) } else { self.read_vml_shape(sc, pict, e, rels, None) };
            out.extend(o.map(|o| (o, links.target(e))));
        }
        out
    }

    /// The first VML drawing and its own target in `pict`, for an OLE object's
    /// picture and a selected `mc:Fallback` preview.
    pub(super) fn read_vml<'a>(&mut self, sc: &mut StoryCtx, pict: &'a El, rels: &Rels) -> Option<(InlineObject, Option<&'a str>)> {
        self.vml_objects(sc, pict, rels, 1, true).into_iter().next()
    }

    /// A native ink preview needs its media and root target, not member targets
    /// belonging to a group the ink renderer will not retain.
    pub(super) fn read_vml_preview<'a>(&mut self, sc: &mut StoryCtx, pict: &'a El, rels: &Rels) -> Option<(InlineObject, Option<&'a str>)> {
        self.vml_objects(sc, pict, rels, 1, false).into_iter().next()
    }

    /// A `v:group`: its own box from its `style`, its members in the space `coordsize` and
    /// `coordorigin` give it. Unlinked nested groups are flattened; a linked group keeps its
    /// own node and target, as in DrawingML. `None` when it has no member we can show. `pict` is the picture the group sits
    /// in, where a member's `v:shapetype` is written.
    fn read_vml_group<'a>(&mut self, sc: &mut StoryCtx, links: &VmlLinks<'a>, grp: &'a El, rels: &Rels) -> Option<InlineObject> {
        let style = grp.attr("style").unwrap_or("");
        let len = |k: &str| vml_style(style, k).and_then(|v| measure(v, 1.0)).unwrap_or(0.0).clamp(0.0, crate::units::MAX_LEN_PT);
        let (w, h) = (len("width"), len("height"));
        let float = vml_float(grp, style, sc.in_hf);
        // The members' space; without a usable `coordsize` it is the group's own box.
        let (ch_w, ch_h) = vml_coordpair(grp, "coordsize").filter(|(cw, ch)| *cw > 0.0 && *ch > 0.0).unwrap_or((w.max(1.0), h.max(1.0)));
        let (cx, cy) = vml_coordpair(grp, "coordorigin").unwrap_or((0.0, 0.0));
        // A space finer than a member's place can say (a canvas of Word 2010 counts in 1/127 pt)
        // is brought to the group's own box. So is that of WordArt, whose letters are sized in points.
        let (kx, ky) = if (ch_w.max(ch_h) > crate::units::MAX_LEN_PT || has_textpath(grp)) && w > 0.0 && h > 0.0 { (w / ch_w, h / ch_h) } else { (1.0, 1.0) };
        let (ch_w, ch_h) = (ch_w * kx, ch_h * ky);
        let mut children = Vec::new();
        let mut remaining = craft_wordmodel::para::MAX_GROUP_CHILDREN;
        self.vml_group_members(
            sc,
            links,
            grp,
            rels,
            VmlGroupSpace { origin: (-cx * kx, -cy * ky), scale: (kx, ky), depth: 0 },
            (&mut children, &mut remaining),
        );
        if children.is_empty() {
            return None;
        }
        Some(InlineObject::Group { w, h, float, ch_w, ch_h, children, canvas: None })
    }

    /// The members of VML group `g` into `out`, mapped into the outermost group's space by `t`
    /// (x0, y0, sx, sy: outer = x0 + inner × sx). A member is placed by `left`/`top` in that
    /// space, except a `v:line`, which carries its own offset in `from`.
    fn vml_group_members<'a>(
        &mut self,
        sc: &mut StoryCtx,
        links: &VmlLinks<'a>,
        g: &'a El,
        rels: &Rels,
        space: VmlGroupSpace,
        output: (&mut Vec<craft_wordmodel::para::GroupChild>, &mut usize),
    ) {
        let (out, remaining) = output;
        let (x0, y0) = space.origin;
        let (sx, sy) = space.scale;
        let max = crate::units::MAX_LEN_PT;
        let fit = |v: f32, lo: f32| craft_wordmodel::geom::finite(v).clamp(lo, max);
        for e in g.els() {
            if *remaining == 0 {
                return;
            }
            if !e.name.starts_with("v:") || e.local() == "shapetype" {
                continue;
            }
            if e.local() == "group" {
                self.vml_group_member(sc, links, e, rels, space, (&mut *out, &mut *remaining));
                continue;
            }
            let style = e.attr("style").unwrap_or("");
            let num = |k: &str| vml_style(style, k).and_then(|v| measure_to(v, 1.0, MAX_GROUP_UNIT)).map_or(0.0, craft_wordmodel::geom::finite);
            let (ox, oy) = (num("left"), num("top"));
            let link = links.keep(self, e);
            let Some(mut obj) = self.read_vml_shape(sc, links.pict, e, rels, Some((sx, sy))) else { continue };
            // A member is placed by `x`/`y`, so a line's own offset comes off the member itself.
            let (dx, dy) = match obj.float_mut() {
                Some(f) => {
                    let d = (f.x, f.y);
                    (f.x, f.y) = (0.0, 0.0);
                    d
                }
                None => (0.0, 0.0),
            };
            *remaining -= 1;
            out.push(craft_wordmodel::para::GroupChild { x: fit(x0 + (ox + dx) * sx, -max), y: fit(y0 + (oy + dy) * sy, -max), obj, link });
        }
    }

    /// An inner group shares its root's retained-member budget. Only a group with its
    /// own target needs a node; unlinked groups keep the established flattening path.
    fn vml_group_member<'a>(
        &mut self,
        sc: &mut StoryCtx,
        links: &VmlLinks<'a>,
        e: &'a El,
        rels: &Rels,
        space: VmlGroupSpace,
        output: (&mut Vec<craft_wordmodel::para::GroupChild>, &mut usize),
    ) {
        if space.depth >= MAX_VML_GROUP_DEPTH {
            return;
        }
        let (out, remaining) = output;
        let (x0, y0) = space.origin;
        let (sx, sy) = space.scale;
        let style = e.attr("style").unwrap_or("");
        let num = |k: &str| vml_style(style, k).and_then(|v| measure_to(v, 1.0, MAX_GROUP_UNIT)).map_or(0.0, craft_wordmodel::geom::finite);
        let ((ox, oy), (ew, eh)) = ((num("left"), num("top")), (num("width"), num("height")));
        let (cw, ch) = vml_coordpair(e, "coordsize").filter(|(cw, ch)| *cw > 0.0 && *ch > 0.0).unwrap_or((ew.max(1.0), eh.max(1.0)));
        let (cox, coy) = vml_coordpair(e, "coordorigin").unwrap_or((0.0, 0.0));
        let link = links.keep(self, e);
        if link.is_none() {
            let (kx, ky) = (ew / cw, eh / ch);
            let nt = (x0 + (ox - cox * kx) * sx, y0 + (oy - coy * ky) * sy, sx * kx, sy * ky);
            self.vml_group_members(
                sc,
                links,
                e,
                rels,
                VmlGroupSpace { origin: (nt.0, nt.1), scale: (nt.2, nt.3), depth: space.depth + 1 },
                (out, remaining),
            );
            return;
        }
        *remaining -= 1;
        let mut children = Vec::new();
        let max = crate::units::MAX_LEN_PT;
        let fit = |v: f32, lo: f32| craft_wordmodel::geom::finite(v).clamp(lo, max);
        let (w, h) = (fit(ew * sx, 0.0), fit(eh * sy, 0.0));
        let (kx, ky) = (w / cw, h / ch);
        self.vml_group_members(
            sc,
            links,
            e,
            rels,
            VmlGroupSpace { origin: (-cox * kx, -coy * ky), scale: (kx, ky), depth: space.depth + 1 },
            (&mut children, &mut *remaining),
        );
        if children.is_empty() {
            *remaining += 1;
            return;
        }
        let mut float = vml_float(e, style, sc.in_hf);
        (float.x, float.y) = (0.0, 0.0);
        let obj = InlineObject::Group { w, h, float, ch_w: w, ch_h: h, children, canvas: None };
        out.push(craft_wordmodel::para::GroupChild { x: fit(x0 + ox * sx, -max), y: fit(y0 + oy * sy, -max), obj, link });
    }

    /// One legacy VML picture, text box, line, rectangle, oval or preset shape (best effort).
    /// `pict` is the picture it sits in, where its `v:shapetype` is written -- for a group's
    /// member too, since Word writes each shapetype once, beside the group rather than inside
    /// it. `grp` scales a member from its group's space, and leaves placing it to the caller.
    fn read_vml_shape(&mut self, sc: &mut StoryCtx, pict: &El, shape: &El, rels: &Rels, grp: Option<(f32, f32)>) -> Option<InlineObject> {
        let style = shape.attr("style").unwrap_or("");
        // A member's own lengths are in its group's units, however fine, until they are scaled.
        let longest = if grp.is_some() { MAX_GROUP_UNIT } else { crate::units::MAX_LEN_PT };
        let len = |k: &str| vml_style(style, k).and_then(|v| measure_to(v, 1.0, longest)).unwrap_or(0.0).max(0.0);
        let (sx, sy) = grp.unwrap_or((1.0, 1.0));
        let (mut w, mut h) = ((len("width") * sx).min(crate::units::MAX_LEN_PT), (len("height") * sy).min(crate::units::MAX_LEN_PT));
        // A member of a group never floats: the group does, and places it.
        let mut float = match grp {
            Some(_) => {
                let mut f = Float { hidden: vml_style(style, "visibility").is_some_and(|v| v.eq_ignore_ascii_case("hidden")), ..Float::default() };
                f.set_spin(vml_spin(style));
                f
            }
            None => vml_float(shape, style, sc.in_hf),
        };
        // A drawing in line with text is, in older files, a floating canvas and in the line a shape
        // that shows nothing but keeps its room: a rectangle, or a picture without a file.
        let room = move |float: Float| InlineObject::Shape {
            kind: ShapeKind::Rectangle,
            w,
            h,
            fill: None,
            stroke: None,
            stroke_width: 0.0,
            float,
            story: None,
            freeform: None,
            effects: ShapeEffects::default(),
            extra: ShapeExtra::default(),
        };
        let keeps_room = grp.is_none() && float.wrap == Wrap::Inline && w > 0.0 && h > 0.0;
        // Its own picture: one in the text of a text box is part of that text.
        if let Some(img) = shape.child("v:imagedata") {
            if keeps_room && !["r:id", "r:pict", "r:href", "src"].iter().any(|k| img.attr(k).is_some()) {
                return Some(room(float));
            }
            // `r:href` names a file outside the package: kept, but never fetched.
            let id = img.attr("r:id").or_else(|| img.attr("r:pict")).or_else(|| img.attr("r:href"))?;
            let media = self.picture_for(rels, id)?;
            let alt = shape.attr("alt").or_else(|| img.attr("o:title")).unwrap_or("").to_string();
            // Brightness and contrast (Word's picture watermark "Washout" sets them, #1711).
            let frac = |k: &str| img.attr(k).and_then(crate::units::vml_number);
            let mut fx = craft_wordmodel::picfx::PicFx::from_vml(frac("gain").unwrap_or(1.0), frac("blacklevel").unwrap_or(0.0));
            let on = |k: &str| img.attr(k).is_some_and(|v| matches!(v.trim(), "t" | "true"));
            fx.recolor.clear = img.attr("chromakey").and_then(vml_color);
            fx.recolor.gray = on("grayscale");
            fx.recolor.black_white = on("bilevel").then_some(50_000);
            // Its own outline only: a picture's shapetype has none, and isn't always written here.
            if shape.attr("stroked").is_some_and(|v| matches!(v.trim(), "t" | "true" | "1")) {
                let color = vml_stroke_prop(shape, None, "color", Some("strokecolor")).map_or(Some(Rgb::BLACK), vml_color);
                let width = shape.attr("strokeweight").and_then(|v| measure(v, 1.0)).unwrap_or(0.75);
                fx.outline = color.map(|c| craft_wordmodel::picfx::PicOutline::new(c, width, Default::default(), Default::default()));
            }
            let crop =
                ["cropleft", "croptop", "cropright", "cropbottom"].map(|key| img.attr(key).and_then(vml_fraction).unwrap_or(0.0).clamp(0.0, 1.0));
            return Some(InlineObject::Image { media, w, h, alt, float, crop, fx, ole: None });
        }
        // The shapetype the shape is drawn from (its `type`, ECMA-376 Part 4 VML), when written in
        // the same picture: what the shape leaves out, it takes from there.
        let type_id = shape.attr("type").map(|t| t.trim().trim_start_matches('#'));
        let shapetype = type_id.and_then(|id| pict.els().find(|e| e.name == "v:shapetype" && e.attr("id") == Some(id)));
        let attr = |name: &str| shape.attr(name).or_else(|| shapetype.and_then(|t| t.attr(name)));
        // A `v:stroke` switches the outline on or off (`on`), colours it (`color`) and can make it
        // fully transparent (`opacity`), as Google Docs writes its invisible horizontal rules
        // (ECMA-376 Part 4 §19.1.2.21). Word resolves each of these per property: the shape's own
        // `v:stroke`, then the shape's attribute (`stroked`, `strokecolor`), then the same two on
        // its shapetype. Freeforms keep the stroke's opacity themselves (below).
        let stroke_prop = |name: &str, shape_attr: Option<&str>| vml_stroke_prop(shape, shapetype, name, shape_attr);
        let enabled = stroke_prop("on", Some("stroked")).is_none_or(|v| {
            let t = v.trim();
            !(t.eq_ignore_ascii_case("f") || t.eq_ignore_ascii_case("false") || t == "0")
        });
        let freeform_stroke = enabled.then(|| stroke_prop("color", Some("strokecolor")).map_or(Some(Rgb::BLACK), vml_color)).flatten();
        let stroke_opacity = stroke_prop("opacity", None).and_then(vml_opacity).unwrap_or(1.0);
        // A fully transparent outline is kept as a shape without one, as Word keeps it.
        let transparent = stroke_opacity == 0.0;
        let stroke = freeform_stroke.filter(|_| !transparent);
        let stroke_width = attr("strokeweight").and_then(|v| measure(v, 1.0)).unwrap_or(0.75).clamp(0.0, 100.0);
        let fill = vml_fill(shape, shapetype);
        let effects = ShapeEffects { shadow: vml_shadow(shape), ..Default::default() };
        let cap = match stroke_prop("endcap", None) {
            Some("square") => craft_wordmodel::connector::LineCap::Square,
            Some("round") => craft_wordmodel::connector::LineCap::Round,
            _ => craft_wordmodel::connector::LineCap::Flat,
        };
        let dash = stroke_prop("dashstyle", None).map(vml_dash).unwrap_or_default();
        let kind = match shape.local() {
            "line" => Some(ShapeKind::Line),
            "rect" => Some(ShapeKind::Rectangle),
            "roundrect" => Some(ShapeKind::RoundedRectangle),
            "oval" => Some(ShapeKind::Ellipse),
            // A preset, unless the shape's own path replaces its shapetype's geometry.
            "shape" if shape.attr("path").is_none() && shape.child("v:path").and_then(|p| p.attr("v")).is_none() => {
                vml_spt(shape, shapetype, type_id).and_then(mso_kind)
            }
            _ => None,
        };
        // What that preset is drawn from, when no kind draws it.
        let mso = if kind.is_some() && shape.local() == "shape" {
            let mut adj = shape.attr("adj").unwrap_or("").split(',').map(|v| v.trim().parse::<i64>().ok());
            let adj = [adj.next().flatten(), adj.next().flatten()];
            let painted = Painted { outline: stroke.is_some(), fill: fill.is_some() };
            vml_spt(shape, shapetype, type_id).map(|spt| mso_shape(spt, adj, w, h, painted)).unwrap_or_default()
        } else {
            MsoShape::default()
        };
        let area = mso.area;
        let (geometry, preset) = mso.own.unzip();
        // Word 2007 WordArt: a `v:shape` whose `v:textpath` draws its `string` (the header watermark
        // is taken before this). Shown as a text box holding that text, in the textpath's font and the
        // shape's `fillcolor`; the box itself has neither fill nor outline, as the letters are the art.
        if shape.local() == "shape"
            && let Some(tp) = shape.child("v:textpath")
            && !tp.attr("on").is_some_and(|v| matches!(v, "f" | "false" | "0"))
            && let Some(text) = tp.attr("string").map(|t| t.chars().take(200).collect::<String>()).filter(|t| !t.trim().is_empty())
            && sc.story_depth < MAX_STORY_DEPTH
        {
            let font = tp
                .attr("style")
                .and_then(|s| vml_style(s, "font-family"))
                .map(|f| css_string(f).chars().take(100).collect::<String>())
                .filter(|f| !f.is_empty());
            // The shapetype's WordArt shape (`o:spt` 136-175) bends the text like DrawingML's warp.
            let warp = vml_spt(shape, shapetype, type_id)
                .and_then(|spt| spt.checked_sub(136))
                .and_then(|i| VML_TEXT_WARPS.get(i as usize))
                .copied()
                .and_then(TextWarp::new);
            // The letters fill the box (`fitshape`): its lines sized to its height, or less for its longest
            // line to fit its width, as a line that wrapped would be cut off with the box.
            let outline = stroke.filter(|_| stroke_width > 0.0).map(|color| craft_wordmodel::wordart::TextOutline {
                color: Some(color),
                width: stroke_width,
                transparency: (1.0 - stroke_opacity) * 100.0,
            });
            let lines = text.lines().count().max(1) as f32;
            let longest = text.lines().map(|l| l.trim_end().chars().count()).max().unwrap_or(0).max(1) as f32;
            let props = CharProps {
                font,
                size: Some(((h * 0.75 / lines).min(w / (longest * 0.65)) * 2.0).floor().clamp(16.0, 400.0) / 2.0),
                // Letters with an outline and no fill colour named have VML's own, white.
                color: attr("fillcolor").and_then(vml_color).or(stroke.map(|_| Rgb(0xFF, 0xFF, 0xFF))).map(TextColor::Rgb),
                // The letters have the outline and cast the shadow, as the box has neither.
                text_effects: (outline.is_some() || effects.shadow.is_some())
                    .then(|| Box::new(craft_wordmodel::wordart::TextEffects { outline, shadow: effects.shadow, ..Default::default() })),
                ..CharProps::default()
            };
            let id = self.doc.add_part(PartKind::TextBox, vec![para_block(Paragraph::with_text(&text, props))]);
            if let Some(part) = self.doc.parts.get_mut(&id) {
                part.body.anchor = craft_wordmodel::props::VAlign::Center;
                part.body.inset = Some([0; 4]);
            }
            return Some(InlineObject::Shape {
                kind: ShapeKind::TextBox,
                w,
                h,
                fill: None,
                stroke: None,
                stroke_width,
                float,
                story: Some(id),
                freeform: None,
                effects: Default::default(),
                extra: ShapeExtra { warp, ..ShapeExtra::default() },
            });
        }
        if let Some((tb, t)) = vml_textbox(shape, 0)
            && sc.story_depth < MAX_STORY_DEPTH
        {
            let id = self.read_textbox(sc, t, rels);
            if let Some(part) = self.doc.parts.get_mut(&id) {
                // Text direction (#5193), as Word reads it: `mso-layout-flow-alt:bottom-to-top` is
                // `vert270` whatever `layout-flow` says; otherwise `layout-flow:vertical…` (also
                // `vertical-ideographic`, our `eaVert`) is `vert`, and anything else horizontal.
                let tb_style = tb.attr("style").unwrap_or("");
                if vml_style(tb_style, "mso-layout-flow-alt").is_some_and(|v| v.eq_ignore_ascii_case("bottom-to-top")) {
                    part.body.vert = craft_wordmodel::props::TextVert::Vert270;
                } else if vml_style(tb_style, "layout-flow").is_some_and(|v| v.to_ascii_lowercase().starts_with("vertical")) {
                    part.body.vert = craft_wordmodel::props::TextVert::Vert;
                }
                // Internal margins `inset="l,t,r,b"` (ECMA-376 Part 4 §19.1.2.22), each one left
                // out keeping Word's default; a bare number is in EMUs, VML's base unit.
                // `o:insetmode="auto"` leaves them to the application.
                let mut inset = craft_wordmodel::TEXT_BOX_INSET;
                let custom = tb.attr("o:insetmode").is_none_or(|m| !m.eq_ignore_ascii_case("auto"));
                for (slot, v) in inset.iter_mut().zip(tb.attr("inset").filter(|_| custom).unwrap_or("").split(',')) {
                    if let Some(pt) = measure(v, 12_700.0) {
                        *slot = (pt.max(0.0) * 12_700.0).round().min(craft_wordmodel::MAX_TEXT_BOX_INSET as f32) as u32;
                    }
                }
                part.body.inset = (inset != craft_wordmodel::TEXT_BOX_INSET).then_some(inset);
                // Resize shape to fit text (DrawingML's `a:spAutoFit`).
                let fit = vml_style(tb.attr("style").unwrap_or(""), "mso-fit-shape-to-text").or_else(|| vml_style(style, "mso-fit-shape-to-text"));
                part.body.auto_fit = fit.is_some_and(|v| v.eq_ignore_ascii_case("t") || v.eq_ignore_ascii_case("true"));
                // Where the text sits between the box's top and bottom (DrawingML's `anchor`).
                if let Some(a) = vml_style(tb.attr("style").unwrap_or(""), "v-text-anchor").or_else(|| vml_style(style, "v-text-anchor")) {
                    let al = a.trim().to_ascii_lowercase();
                    part.body.anchor = if al.starts_with("middle") || al == "center" {
                        craft_wordmodel::props::VAlign::Center
                    } else if al.starts_with("bottom") {
                        craft_wordmodel::props::VAlign::Bottom
                    } else {
                        craft_wordmodel::props::VAlign::Top
                    };
                }
            }
            let story = Some(id);
            if let Some(part) = self.doc.parts.get_mut(&id) {
                part.body.area = area;
            }
            // Text in a preset shape keeps the shape around it; otherwise it is a text box.
            let kind = if geometry.is_some() { Some(ShapeKind::Freeform) } else { kind }
                .filter(|k| *k != ShapeKind::Rectangle && !k.is_open())
                .unwrap_or(ShapeKind::TextBox);
            return Some(InlineObject::Shape {
                kind,
                w,
                h,
                fill,
                stroke,
                stroke_width,
                float,
                story,
                freeform: geometry,
                effects,
                extra: ShapeExtra { cap, preset, dash, ..Default::default() },
            });
        }
        // A freeform: its `path`, in its `coordsize` space; a `v:fill` with no opacity
        // or `nf` in the path leaves it unfilled. Not WordArt (`v:textpath`).
        if shape.local() == "shape"
            && shape.child("v:textpath").is_none()
            && let Some(path) = shape.attr("path")
            && let Some(vp) = crate::read::freeform::vml_path(path, shape.attr("coordsize"), shape.attr("coordorigin"), w, h)
        {
            let opacity = |el: &str| shape.child(el).and_then(|e| e.attr("opacity")).and_then(vml_opacity).unwrap_or(1.0);
            let fill = fill.filter(|_| !vp.no_fill && opacity("v:fill") > 0.0);
            let stroke = freeform_stroke.filter(|_| !vp.no_stroke);
            if stroke.is_none() && fill.is_none() {
                return None;
            }
            let mut f = vp.freeform;
            f.alpha = stroke_opacity;
            return Some(InlineObject::Shape {
                kind: ShapeKind::Freeform,
                w,
                h,
                fill,
                stroke,
                stroke_width,
                float,
                story: None,
                freeform: Some(Arc::new(f)),
                effects,
                extra: ShapeExtra { cap, dash, ..Default::default() },
            });
        }
        let kind = if geometry.is_some() { ShapeKind::Freeform } else { kind? };
        let mut extra = ShapeExtra { cap, preset, dash, ..Default::default() };
        // A horizontal rule (`o:hr`, a pasted `<hr>`): across `o:hrpct` tenths of a percent of its
        // line, or its own width (`o:hrpct="0"`); a width of 0 with no percentage is the whole
        // line. `o:hralign` places a shorter one (Word, measured: 50 % centred, left, right).
        // Only a rule in the text, shown: a positioned or hidden one stays a plain shape, which
        // keeps its placement and visibility when saved.
        if attr("o:hr").is_some_and(|v| matches!(v.trim(), "t" | "true" | "1")) && float.wrap == Wrap::Inline && !float.hidden {
            let tenths = attr("o:hrpct").and_then(|v| v.trim().parse::<f32>().ok()).filter(|p| p.is_finite() && *p > 0.0);
            let pct = tenths.map_or(if w > 0.0 { 0.0 } else { 100.0 }, |t| (t / 10.0).min(100.0));
            let align = match attr("o:hralign").map(|a| a.trim().to_ascii_lowercase()).as_deref() {
                Some("center") => craft_wordmodel::props::Align::Center,
                Some("right") => craft_wordmodel::props::Align::Right,
                _ => craft_wordmodel::props::Align::Left,
            };
            let standard = attr("o:hrstd").is_some_and(|v| matches!(v.trim(), "t" | "true" | "1"));
            extra.hr = Some(craft_wordmodel::connector::HorizontalRule { pct, align, standard });
        }
        if kind == ShapeKind::Line {
            // Arrowheads (`v:stroke` startarrow / endarrow, with their width and length): any but
            // `none` is drawn.
            use craft_wordmodel::connector::{ArrowKind, ArrowSize, ArrowStyle};
            let stroke = shape.child("v:stroke");
            let arrow = |end: &str| {
                let s = stroke?;
                let kind = s.attr(&format!("{end}arrow")).filter(|v| *v != "none")?;
                let size = |what: &str| ArrowSize::from_vml(s.attr(&format!("{end}arrow{what}")).unwrap_or("medium"));
                Some(ArrowStyle { kind: ArrowKind::from_vml(kind), width: size("width"), length: size("length") })
            };
            if let Some(style) = arrow("start") {
                extra.arrow_start = true;
                extra.start_style = style;
            }
            if let Some(style) = arrow("end") {
                extra.arrow_end = true;
                extra.end_style = style;
            }
        }
        if shape.local() == "line" {
            // A line runs `from` → `to` (points, offsets from where its style places it). A preset
            // line (`v:shape`) runs corner to corner of the box its style gives it.
            let pt = |name: &str| -> (f32, f32) {
                let v = shape.attr(name).unwrap_or("0,0");
                let (x, y) = v.split_once(',').unwrap_or((v, "0"));
                let m = |s: &str| measure_to(s, 1.0, longest).map_or(0.0, craft_wordmodel::geom::finite);
                (m(x), m(y))
            };
            let ((x0, y0), (x1, y1)) = (pt("from"), pt("to"));
            let max = crate::units::MAX_LEN_PT;
            (w, h) = (((x1 - x0).abs() * sx).min(max), ((y1 - y0).abs() * sy).min(max));
            float.x = (float.x + x0.min(x1)).clamp(-longest, longest);
            float.y = (float.y + y0.min(y1)).clamp(-longest, longest);
            // Drawn top-left to bottom-right; flipped for the other directions.
            float.flip_h ^= x1 < x0;
            float.flip_v ^= y1 < y0;
        }
        if stroke.is_none() && !transparent && (fill.is_none() || kind == ShapeKind::Line) {
            return (keeps_room && kind == ShapeKind::Rectangle).then(|| room(float));
        }
        Some(InlineObject::Shape {
            kind,
            w,
            h,
            fill: fill.filter(|_| kind != ShapeKind::Line),
            stroke,
            stroke_width,
            float,
            story: None,
            freeform: geometry,
            effects,
            extra,
        })
    }

    /// An OLE object (`w:object`, ECMA-376 §17.3.3.19): shown as its picture (VML, or a DrawingML
    /// picture in `w:drawing`), and kept whole so saving writes the object back.
    pub(super) fn read_object(&mut self, sc: &mut StoryCtx, obj: &El, rels: &Rels) -> Option<(InlineObject, Option<String>)> {
        let (mut o, link) = match self.read_vml(sc, obj, rels) {
            Some((mut object, target)) => {
                // Its markup is written back as it was, `z-index` included (`embedded_xml`).
                if let Some(float) = object.float_mut() {
                    float.z = 0;
                }
                (object, target.and_then(|target| self.keep_drawing_link(target)))
            }
            None => {
                let d = obj.child("w:drawing")?;
                (self.read_drawing(sc, d, rels)?, self.drawing_link(d, rels))
            }
        };
        if let InlineObject::Image { ole, .. } = &mut o {
            *ole = self.keep_embedded(obj, rels, &[]);
        }
        Some((o, link))
    }

    /// A Word signature line (Insert › Signature Line): a `w:pict` whose one VML picture carries
    /// an `o:signatureline` (the suggested signer, title, e-mail and instructions). Shown as its
    /// picture, and kept whole like an OLE object so saving writes the signature line back,
    /// still signable in Word, not a plain picture. The same for a floating OLE object, which Word
    /// writes as such a `w:pict` with its `o:OLEObject`. `None` for any other `w:pict`.
    pub(super) fn read_kept_pict(&mut self, sc: &mut StoryCtx, pict: &El, rels: &Rels) -> Option<(InlineObject, Option<String>)> {
        let mut drawings = pict.els().filter(|e| e.name.starts_with("v:") && e.local() != "shapetype");
        let shape = drawings.next().filter(|s| s.name == "v:shape")?;
        if drawings.next().is_some() || shape.child("o:signatureline").or_else(|| pict.child("o:OLEObject")).is_none() {
            return None;
        }
        let mut o = self.read_vml_shape(sc, pict, shape, rels, None)?;
        if let InlineObject::Image { ole, .. } = &mut o {
            *ole = self.keep_embedded(pict, rels, &[]);
        }
        Some((o, VmlLinks::new(pict, true).target(shape).and_then(|target| self.keep_drawing_link(target))))
    }
}

/// The DrawingML text warps of VML's WordArt shapes, `o:spt` 136 (plain text) to 175 (can down), in
/// order: the same shapes under their DrawingML names (`ST_TextShapeType`).
const VML_TEXT_WARPS: [&str; 40] = [
    "textPlain",
    "textStop",
    "textTriangle",
    "textTriangleInverted",
    "textChevron",
    "textChevronInverted",
    "textRingInside",
    "textRingOutside",
    "textArchUp",
    "textArchDown",
    "textCircle",
    "textButton",
    "textArchUpPour",
    "textArchDownPour",
    "textCirclePour",
    "textButtonPour",
    "textCurveUp",
    "textCurveDown",
    "textCascadeUp",
    "textCascadeDown",
    "textWave1",
    "textWave2",
    "textDoubleWave1",
    "textWave4",
    "textInflate",
    "textDeflate",
    "textInflateBottom",
    "textDeflateBottom",
    "textInflateTop",
    "textDeflateTop",
    "textDeflateInflate",
    "textDeflateInflateDeflate",
    "textFadeRight",
    "textFadeLeft",
    "textFadeUp",
    "textFadeDown",
    "textSlantUp",
    "textSlantDown",
    "textCanUp",
    "textCanDown",
];

/// The largest number read in a group's own units, before its scale turns them into points.
const MAX_GROUP_UNIT: f32 = 1e9;

/// A VML outline's dashes (`dashstyle`, ECMA-376 Part 4 §19.1.2.21): a name, or dash and space
/// lengths in line widths, of which the ones Word writes are read.
fn vml_dash(v: &str) -> LineDash {
    match v.trim().to_ascii_lowercase().as_str() {
        "shortdash" | "3 1" => LineDash::SystemDash,
        "shortdot" | "1 1" => LineDash::SystemDot,
        "shortdashdot" | "3 1 1 1" => LineDash::SystemDashDot,
        "shortdashdotdot" | "3 1 1 1 1 1" => LineDash::SystemDashDotDot,
        "dot" => LineDash::Dot,
        "dash" => LineDash::Dash,
        "longdash" => LineDash::LongDash,
        "dashdot" => LineDash::DashDot,
        "longdashdot" => LineDash::LongDashDot,
        "longdashdotdot" => LineDash::LongDashDotDot,
        _ => LineDash::Solid,
    }
}

/// Whether group `g` has WordArt (`v:textpath`) in it, itself or in a group inside it.
fn has_textpath(g: &El) -> bool {
    g.els().any(|e| match e.local() {
        "group" => has_textpath(e),
        "shape" => e.child("v:textpath").is_some(),
        _ => false,
    })
}

/// A VML shape's preset type (`o:spt`): its own, its shapetype's, or the number in Word's
/// shapetype id `_x0000_tNN` (`type_id`), Word writing each shapetype only at its first use.
fn vml_spt(shape: &El, shapetype: Option<&El>, type_id: Option<&str>) -> Option<u32> {
    let num = |v: &str| v.trim().parse::<u32>().ok();
    shape
        .attr("o:spt")
        .and_then(num)
        .or_else(|| shapetype.and_then(|t| t.attr("o:spt")).and_then(num))
        .or_else(|| type_id?.strip_prefix("_x0000_t").and_then(num))
}

/// The value of property `key` in a VML `style` attribute (CSS declarations; the last one wins).
/// The first `v:textbox` under `e` holding text, with its `w:txbxContent` (depth-first, bounded
/// like `El::find`): in a group, a member's margins go with that member's text.
/// A VML `coordsize="w,h"` or `coordorigin="x,y"` pair (ECMA-376 Part 4 §14.1.2): the member
/// space of a group, in its own unitless coordinates.
fn vml_coordpair(e: &El, name: &str) -> Option<(f32, f32)> {
    let v = e.attr(name)?;
    let (x, y) = v.split_once(',')?;
    let n = |s: &str| measure_to(s.trim(), 1.0, MAX_GROUP_UNIT).map(craft_wordmodel::geom::finite);
    Some((n(x)?, n(y)?))
}

fn vml_textbox(e: &El, depth: usize) -> Option<(&El, &El)> {
    if depth > crate::xml::MAX_DEPTH {
        return None;
    }
    e.els().find_map(|c| match c.child("w:txbxContent") {
        Some(t) if c.name == "v:textbox" => Some((c, t)),
        _ => vml_textbox(c, depth + 1),
    })
}

pub(crate) fn vml_style<'a>(style: &'a str, key: &str) -> Option<&'a str> {
    style.rsplit(';').filter_map(|d| d.split_once(':')).find(|(k, _)| k.trim().eq_ignore_ascii_case(key)).map(|(_, v)| v.trim())
}

/// A `v:textpath` style value with one pair of surrounding quotes removed and the writer's CSS
/// escapes mapped back: `\` + up to six hex digits + one optional space is that character, and
/// `\x` is `x` (#3994; `write::watermark::run` writes them). Only the surrounding pair goes, so a
/// font name that starts or ends with an apostrophe keeps it. Word writes font names raw, and a
/// lone trailing `\` none of CSS would accept stays literal.
fn css_string(v: &str) -> String {
    let v = v.trim();
    let v = ['"', '\''].into_iter().find_map(|q| v.strip_prefix(q)?.strip_suffix(q)).unwrap_or(v).trim();
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let mut hex = String::new();
        while hex.len() < 6 {
            match chars.clone().next() {
                Some(h) if h.is_ascii_hexdigit() => {
                    hex.push(h);
                    chars.next();
                }
                _ => break,
            }
        }
        if hex.is_empty() {
            match chars.next() {
                Some(e) => out.push(e),
                None => out.push('\\'),
            }
        } else {
            if let Some(d) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                out.push(d);
            }
            // One whitespace after the escape is its terminator, not part of the value.
            if chars.clone().next().is_some_and(char::is_whitespace) {
                chars.next();
            }
        }
    }
    out
}

/// Placement of a VML shape (ECMA-376 Part 4, VML): `position:absolute` in its style makes it
/// float, offset by `left`/`margin-left` and `top`/`margin-top` from the area named by
/// `mso-position-horizontal-relative` / `mso-position-vertical-relative` (unless aligned with
/// `mso-position-horizontal` / `mso-position-vertical`), wrapped as its `w10:wrap` says. Without
/// wrapping (`none`, or no `w10:wrap`) it's in front of the text, or behind it at a negative
/// `z-index`, which is also its stacking order. Anything else stays inline.
pub(crate) fn vml_float(shape: &El, style: &str, in_hf: bool) -> Float {
    let get = |k: &str| vml_style(style, k);
    let hidden = get("visibility").is_some_and(|v| v.eq_ignore_ascii_case("hidden"));
    if !get("position").is_some_and(|p| p.eq_ignore_ascii_case("absolute")) {
        // Inline: only the turn (an OLE object turned in WordCraft is saved so, #319).
        let mut f = Float { hidden, ..Float::default() };
        f.set_spin(vml_spin(style));
        return f;
    }
    let off = |k: &str| get(k).and_then(|v| measure(v, 1.0)).unwrap_or(0.0);
    let max = crate::units::MAX_LEN_PT;
    let z_index = get("z-index").and_then(int);
    let behind = z_index.is_some_and(|z| z < 0);
    let wrap_el = shape.child("w10:wrap");
    let wrap_type = wrap_el.and_then(|w| w.attr("type")).unwrap_or("none");
    let wrap = match wrap_type {
        t if t.eq_ignore_ascii_case("square") => Wrap::Square,
        t if t.eq_ignore_ascii_case("tight") => Wrap::Tight,
        t if t.eq_ignore_ascii_case("through") => Wrap::Through,
        t if t.eq_ignore_ascii_case("topAndBottom") || t.eq_ignore_ascii_case("top-and-bottom") => Wrap::TopAndBottom,
        _ if behind => Wrap::BehindText,
        _ => Wrap::InFrontOfText,
    };
    let wrap_text = wrap_el.and_then(|w| w.attr("side")).and_then(craft_wordmodel::para::WrapText::from_ooxml).unwrap_or_default();
    let h_rel_str = get("mso-position-horizontal-relative").unwrap_or("text");
    let h_rel = match h_rel_str {
        s if s.eq_ignore_ascii_case("page") => Anchor::Page,
        s if s.eq_ignore_ascii_case("margin") => Anchor::Margin,
        s if s.eq_ignore_ascii_case("char") => Anchor::Character,
        s if s.eq_ignore_ascii_case("left-margin-area") => Anchor::LeftMargin,
        s if s.eq_ignore_ascii_case("right-margin-area") => Anchor::RightMargin,
        s if s.eq_ignore_ascii_case("inner-margin-area") => Anchor::InsideMargin,
        s if s.eq_ignore_ascii_case("outer-margin-area") => Anchor::OutsideMargin,
        _ => Anchor::Column,
    };
    let v_rel_str = get("mso-position-vertical-relative").unwrap_or("text");
    let v_rel = match v_rel_str {
        s if s.eq_ignore_ascii_case("page") => Anchor::Page,
        s if s.eq_ignore_ascii_case("margin") => Anchor::Margin,
        s if s.eq_ignore_ascii_case("line") => Anchor::Line,
        s if s.eq_ignore_ascii_case("top-margin-area") => Anchor::TopMargin,
        s if s.eq_ignore_ascii_case("bottom-margin-area") => Anchor::BottomMargin,
        s if s.eq_ignore_ascii_case("inner-margin-area") => Anchor::InsideMargin,
        s if s.eq_ignore_ascii_case("outer-margin-area") => Anchor::OutsideMargin,
        _ => Anchor::Paragraph,
    };
    let dist = |k: &str| get(k).and_then(|v| measure(v, 1.0)).unwrap_or(0.0).clamp(0.0, 1584.0);
    let mut f = Float {
        wrap,
        wrap_text,
        h_rel,
        v_rel,
        x: (off("left") + off("margin-left")).clamp(-max, max),
        y: (off("top") + off("margin-top")).clamp(-max, max),
        h_align: get("mso-position-horizontal").and_then(FloatAlign::from_ooxml),
        v_align: get("mso-position-vertical").and_then(FloatAlign::from_ooxml),
        dist: dist("mso-wrap-distance-left").max(dist("mso-wrap-distance-right")),
        dist_top: dist("mso-wrap-distance-top"),
        dist_bottom: dist("mso-wrap-distance-bottom"),
        hidden,
        z: vml_stacking(z_index),
        behind: behind && !matches!(wrap, Wrap::BehindText | Wrap::InFrontOfText),
        // Word for Mac draws a VML shape anchored in a header table cell on the page whatever
        // `o:allowincell` says (user-checked), as for Word's picture and text watermarks. In the
        // body, Layout in table cell off (`o:allowincell="f"`) places the shape outside its cell,
        // and the cell's text doesn't wrap around it (user-checked in Word for Windows); without
        // the attribute the shape is laid out in its cell.
        outside_cell: in_hf || shape.attr("o:allowincell").is_some_and(|v| matches!(v.trim(), "f" | "false" | "0")),
        ..Float::default()
    };
    f.set_spin(vml_spin(style));
    f
}

/// A VML `z-index` as [`Float::z`]: the `relativeHeight` Word writes for the same object, kept one
/// more. It is the same number in front of the text; behind it, Word writes it 0x1E000000 less, and
/// this crate's writer 2^31 less, for orders Word's range has no room for. 0 without one.
fn vml_stacking(z_index: Option<i64>) -> u32 {
    let Some(z) = z_index else { return 0 };
    let raw = match z {
        0.. => z,
        -0x1E00_0000.. => z + 0x1E00_0000,
        _ => z + (1 << 31),
    };
    u32::try_from(raw.clamp(0, i64::from(i32::MAX))).unwrap_or(0) + 1
}

/// Word's text watermark (Design › Watermark): a VML shape in a header whose `v:textpath` draws
/// its `string` as text (ECMA-376 Part 4, VML `textpath`), in the textpath's `font-family`, filled
/// with the shape's `fillcolor`, semitransparent when its `v:fill` has an `opacity` below 1, and
/// diagonal when the shape is turned. Only Word's watermark shape counts (its `id`), or text
/// placed absolutely and centred both ways; other header WordArt (a logo or a title) is None.
fn vml_watermark(shape: &El) -> Option<craft_wordmodel::Watermark> {
    let tp = shape.child("v:textpath")?;
    if tp.attr("on").is_some_and(|v| matches!(v, "f" | "false" | "0")) {
        return None;
    }
    let style = shape.attr("style").unwrap_or("");
    let centred = |k: &str| vml_style(style, k).is_some_and(|v| v.eq_ignore_ascii_case("center"));
    let word = shape.attr("id").is_some_and(|id| id.starts_with("PowerPlusWaterMarkObject"));
    let placed = vml_style(style, "position").is_some_and(|p| p.eq_ignore_ascii_case("absolute"))
        && centred("mso-position-horizontal")
        && centred("mso-position-vertical");
    if !word && !placed {
        return None;
    }
    let text: String = tp.attr("string")?.chars().take(200).collect();
    if text.trim().is_empty() {
        return None;
    }
    let default = craft_wordmodel::Watermark::default();
    let font = tp
        .attr("style")
        .and_then(|s| vml_style(s, "font-family"))
        .map(|f| css_string(f).chars().take(100).collect::<String>())
        .filter(|f| !f.is_empty())
        .unwrap_or(default.font);
    let color = shape.attr("fillcolor").and_then(vml_color).unwrap_or(default.color);
    let opacity = shape.child("v:fill").and_then(|f| f.attr("opacity")).and_then(vml_opacity).unwrap_or(1.0);
    // The box the text is stretched to (`fitshape`).
    let len = |k: &str| vml_style(style, k).and_then(|v| measure(v, 1.0)).filter(|v| v.is_finite() && *v > 0.0).map(|v| v.min(4000.0));
    let size = len("width").zip(len("height")).map(|(w, h)| [w, h]);
    Some(craft_wordmodel::Watermark { text, font, color, diagonal: vml_spin(style).deg != 0.0, semitransparent: opacity < 1.0, size })
}

/// A `v:shadow` that is on: Word draws it without a blur, `offset` away (2 pt each way when it
/// doesn't say). The second shadow of an embossed or double one is left out.
fn vml_shadow(shape: &El) -> Option<Shadow> {
    let v = shape.child("v:shadow")?;
    if !v.attr("on").is_some_and(|v| matches!(v.trim(), "t" | "true" | "1")) {
        return None;
    }
    let mut offset = v.attr("offset").unwrap_or("").split(',').map(|v| measure(v.trim(), 1.0).unwrap_or(2.0));
    let (dx, dy) = (offset.next().unwrap_or(2.0), offset.next().unwrap_or(2.0));
    let opacity = v.attr("opacity").and_then(vml_opacity).unwrap_or(1.0);
    let shadow = Shadow {
        color: v.attr("color").and_then(vml_color).unwrap_or(Rgb(0x80, 0x80, 0x80)),
        transparency: (1.0 - opacity) * 100.0,
        blur: 0.0,
        distance: dx.hypot(dy),
        angle: dy.atan2(dx).to_degrees(),
        rot_with_shape: false,
    };
    Some(shadow.sanitized())
}

/// A VML `opacity`, 0..=1.
fn vml_opacity(v: &str) -> Option<f32> {
    vml_fraction(v).map(|f| f.clamp(0.0, 1.0))
}

/// One stroke property as Word resolves it: the shape's own `v:stroke` attribute `name`, then the
/// shape's attribute `shape_attr` (`stroked`, `strokecolor`), then the same two on its shapetype.
fn vml_stroke_prop<'a>(shape: &'a El, shapetype: Option<&'a El>, name: &str, shape_attr: Option<&str>) -> Option<&'a str> {
    let level = move |e: &'a El| e.child("v:stroke").and_then(|s| s.attr(name)).or_else(move || shape_attr.and_then(|a| e.attr(a)));
    level(shape).or_else(|| shapetype.and_then(level))
}

/// A VML shape's turn: `rotation` in degrees, or 65536ths of one with an `fd` suffix; `flip`: `x`
/// and/or `y`.
fn vml_spin(style: &str) -> craft_wordmodel::geom::Spin {
    let get = |k: &str| vml_style(style, k);
    let rot = get("rotation").and_then(|v| match v.strip_suffix("fd") {
        Some(fd) => fd.trim().parse::<f32>().ok().map(|f| f / 65_536.0),
        None => v.trim().parse::<f32>().ok(),
    });
    let flip = get("flip").unwrap_or("");
    craft_wordmodel::geom::Spin::new(rot.unwrap_or(0.0), flip.contains('x'), flip.contains('y'))
}
