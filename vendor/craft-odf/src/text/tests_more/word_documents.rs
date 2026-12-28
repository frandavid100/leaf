//! Leaf: documents that come from Word, written so that LibreOffice shows them as it shows the
//! original: what ODF can say of them in another way than Word does.

use crate::text::tests::{content_of, entry};
use crate::text::{export, import};
use craft_wordmodel::para_block;
use craft_wordmodel::control::{ContentControl, ControlKind, ListItem};
use craft_wordmodel::numbering::{AbstractNum, Level, LevelSuffix, Num, Numbering};
use craft_wordmodel::para::{Anchor, InlineObject, PAGE_BREAK, Paragraph};
use craft_wordmodel::props::{Align, CharProps, NumRef, ParaProps, TableFloat};
use craft_wordmodel::section::{Columns, HeaderSet, NumFormat, SectionProps, SectionStart};
use craft_wordmodel::table::Table;
use craft_wordmodel::{Block, Document, Part};
use std::sync::Arc;

fn plain(text: &str) -> Paragraph {
    Paragraph::with_text(text, CharProps::default())
}

fn doc(paras: Vec<Paragraph>) -> Document {
    let mut d = Document::new();
    d.body = paras.into_iter().map(para_block).collect();
    d
}

fn content(d: &Document) -> String {
    content_of(&export(d).unwrap())
}

/// The markup of the first element that starts with `from`, to `to`.
fn cut<'a>(xml: &'a str, from: &str, to: &str) -> &'a str {
    let at = xml.find(from).unwrap_or_else(|| panic!("no {from}: {xml}"));
    let len = xml[at..].find(to).unwrap_or_else(|| panic!("no {to}: {xml}"));
    &xml[at..at + len]
}

fn listed(d: &mut Document, level: Level) {
    let abstracts = vec![AbstractNum { id: 1, levels: vec![level], ..Default::default() }];
    d.numbering = Arc::new(Numbering { abstracts, nums: vec![Num { id: 1, abstract_id: 1, ..Default::default() }] });
    for b in &mut d.body {
        if let Block::Para(p) = Arc::make_mut(b) {
            p.props.numbering = Some(NumRef { num: 1, level: 0 });
        }
    }
}

#[test]
fn a_symbol_font_bullet_is_the_character_it_shows() {
    let mut d = doc(vec![plain("Item")]);
    let chr = CharProps { font: Some("Wingdings".into()), ..Default::default() };
    listed(&mut d, Level { format: NumFormat::Bullet, text: "\u{f0a7}".into(), chr, suffix: LevelSuffix::Space, ..Default::default() });
    let c = content(&d);
    let level = cut(&c, "<text:list-level-style-bullet", "</text:list-level-style-bullet>");
    assert!(level.contains("text:bullet-char=\"\u{25aa}\"") && level.contains("text:label-followed-by=\"space\""), "{level}");
    assert!(!c.contains("Wingdings"), "{c}");
    // What follows the label is read back.
    let back = import(&export(&d).unwrap()).unwrap();
    assert!(back.numbering.abstracts.iter().any(|a| a.levels.first().is_some_and(|l| l.suffix == LevelSuffix::Space)));
}

#[test]
fn a_list_label_has_the_look_of_its_level() {
    let mut d = doc(vec![plain("Item")]);
    listed(&mut d, Level { chr: CharProps { bold: Some(true), ..Default::default() }, ..Default::default() });
    let c = content(&d);
    let name = cut(&c, "loext:marker-style-name=\"", "\">").trim_start_matches("loext:marker-style-name=\"");
    let style = cut(&c, &format!("<style:style style:name=\"{name}\" style:family=\"text\""), "</style:style>");
    assert!(style.contains("fo:font-weight=\"bold\""), "{style}");
}

#[test]
fn what_follows_a_page_break_at_a_paragraphs_end_starts_the_page() {
    let c = content(&doc(vec![plain(&format!("One{PAGE_BREAK}")), plain("Two")]));
    assert_eq!((c.matches("<text:p ").count(), c.matches("fo:break-before=\"page\"").count()), (2, 1), "{c}");
}

#[test]
fn a_column_break_in_a_paragraph_starts_a_column() {
    let c = content(&doc(vec![plain("One\u{E}Two")]));
    assert_eq!((c.matches("<text:p ").count(), c.matches("fo:break-before=\"column\"").count()), (2, 1), "{c}");
}

#[test]
fn a_header_out_of_use_is_not_written() {
    let mut d = doc(vec![plain("x")]);
    for (id, text) in [(1, "Every page"), (2, "First page")] {
        d.parts.insert(id, Part { blocks: vec![para_block(plain(text))], ..Default::default() });
    }
    d.last_section.headers = HeaderSet { default: Some(1), first: Some(2), even: None };
    let styles = |d: &Document| entry(&export(d).unwrap(), "styles.xml");
    let s = styles(&d);
    assert!(s.contains("Every page") && !s.contains("First page"), "{s}");
    d.last_section.title_page = true;
    let s = styles(&d);
    assert!(s.contains("<style:header-first>") && s.contains("First page"), "{s}");
}

#[test]
fn columns_and_margins_of_continuous_sections_are_theirs() {
    let page = SectionProps::default();
    let two = Columns { count: 2, ..Default::default() };
    let mut first = plain("One column");
    first.section = Some(Box::new(page.clone()));
    let mut second = plain("Two columns");
    second.section = Some(Box::new(SectionProps { start: SectionStart::Continuous, columns: two.clone(), ..page.clone() }));
    let mut d = doc(vec![first, second, plain("Moved in")]);
    d.last_section = SectionProps { start: SectionStart::Continuous, margin_left: page.margin_left + 20.0, ..page.clone() };
    let bytes = export(&d).unwrap();
    let c = content_of(&bytes);
    assert_eq!(c.matches("<text:section ").count(), 2, "{c}");
    assert!(c.contains("fo:column-count=\"2\"") && c.contains("fo:margin-left=\"20pt\" fo:margin-right=\"0pt\""), "{c}");

    // The first one with columns: they are its section's, not the page's, and are read back.
    let mut first = plain("Two columns");
    first.section = Some(Box::new(SectionProps { columns: two, ..page.clone() }));
    let mut d = doc(vec![first, plain("One column")]);
    d.last_section = SectionProps { start: SectionStart::Continuous, ..page };
    let bytes = export(&d).unwrap();
    assert!(!entry(&bytes, "styles.xml").contains("fo:column-count=\"2\""));
    let back = import(&bytes).unwrap();
    let ended = back.body.iter().filter_map(|b| b.as_para()).find_map(|p| p.section.clone()).expect("a section");
    assert_eq!((ended.columns.count, back.last_section.columns.count), (2, 1));
}

#[test]
fn a_page_that_starts_in_a_columned_section_keeps_its_columns() {
    let page = SectionProps::default();
    let mut first = plain("Page one");
    first.section = Some(Box::new(page.clone()));
    let mut second = plain("Page two, two columns");
    second.section = Some(Box::new(SectionProps { columns: Columns { count: 2, ..Default::default() }, ..page.clone() }));
    let mut d = doc(vec![first, second, plain("One column")]);
    d.last_section = SectionProps { start: SectionStart::Continuous, ..page };
    let back = import(&export(&d).unwrap()).unwrap();
    let mut sections: Vec<_> = back.body.iter().filter_map(|b| b.as_para()).filter_map(|p| p.section.as_deref()).collect();
    sections.push(&back.last_section);
    let seen: Vec<_> = sections.iter().map(|s| (s.start, s.columns.count)).collect();
    assert_eq!(seen, [(SectionStart::NextPage, 1), (SectionStart::NextPage, 2), (SectionStart::Continuous, 1)]);
}

fn with_table(change: impl FnOnce(&mut Table)) -> Document {
    let mut t = Table::new(2, 2, 200.0);
    change(&mut t);
    let mut d = doc(vec![plain("After")]);
    d.body.insert(0, Arc::new(Block::Table(t)));
    d
}

#[test]
fn a_floating_table_is_in_a_frame_of_the_next_paragraph() {
    let float = TableFloat { h_rel: Anchor::Page, v_rel: Anchor::Page, x: 100.0, y: 80.0, h_align: None, v_align: None, dist: [9.0; 4], overlap: true };
    let c = content(&with_table(|t| t.props.float = Some(float)));
    let p = cut(&c, "<text:p ", "After");
    assert!(p.contains("<draw:frame ") && p.contains("<table:table ") && p.contains("loext:may-break-between-pages=\"true\""), "{p}");
    // Nothing to anchor it to: it stays in the text.
    let mut alone = with_table(|t| t.props.float = Some(float));
    alone.body.truncate(1);
    let c = content(&alone);
    assert!(c.contains("<table:table ") && !c.contains("<draw:frame "), "{c}");
}

#[test]
fn a_tables_indent_is_its_margin() {
    let d = with_table(|t| {
        t.props.indent = Some(30.0);
        t.props.align = Some(Align::Left);
    });
    let bytes = export(&d).unwrap();
    let style = cut(&content_of(&bytes), "<style:table-properties", ">").to_string();
    assert!(style.contains("table:align=\"left\" fo:margin-left=\"30pt\" table:border-model=\"collapsing\""), "{style}");
    let back = import(&bytes).unwrap();
    let indent = back.body.iter().find_map(|b| if let Block::Table(t) = &**b { t.props.indent } else { None });
    assert_eq!(indent, Some(30.0));
}

#[test]
fn a_row_shorter_than_its_table_ends_with_its_line() {
    let d = with_table(|t| {
        t.rows[0].cells.truncate(1);
    });
    let c = content(&d);
    let style = cut(&c, "<style:table-cell-properties", "/>");
    assert!(!style.contains("fo:border-right=\"none\""), "{style}");
}

fn with_object(o: InlineObject, end: Option<&str>) -> Document {
    let mut p = plain("");
    p.insert_object(0, o, &CharProps::default()).unwrap();
    if let Some(text) = end {
        let at = p.text.len();
        p.insert_text(at, text, &CharProps::default()).unwrap();
        let at = p.text.len();
        p.insert_object(at, InlineObject::ControlEnd, &CharProps::default()).unwrap();
    }
    doc(vec![p])
}

#[test]
fn content_controls_are_controls_of_the_text() {
    let items = vec![ListItem { display: "Red & blue".into(), value: "rb".into() }, ListItem { display: "Green".into(), value: String::new() }];
    let mut control = ContentControl::new(ControlKind::DropDown { items: items.clone(), last_value: String::new() });
    (control.title, control.tag) = ("Colour".into(), "colour".into());
    let bytes = export(&with_object(InlineObject::ControlStart { control: Box::new(control) }, Some("Green"))).unwrap();
    let c = content_of(&bytes);
    assert!(c.contains("<loext:content-control ") && c.contains("loext:dropdown=\"true\"") && !c.contains("<office:forms"), "{c}");
    let back = import(&bytes).unwrap();
    let p = back.body[0].as_para().unwrap();
    let read = p.objects.iter().find_map(|o| if let InlineObject::ControlStart { control } = o { Some(control) } else { None }).expect("a control");
    assert_eq!((read.title.as_str(), read.tag.as_str()), ("Colour", "colour"));
    assert_eq!(read.kind.items(), Some(&items));
    assert!(p.plain_text().contains("Green"));
}

#[test]
fn an_older_forms_check_box_shows_its_box() {
    let field = |on: u8| InlineObject::Field {
        instr: "FORMCHECKBOX".into(),
        result: String::new(),
        locked: false,
        dirty: false,
        code: false,
        form: format!("<w:ffData><w:name w:val=\"C\"/><w:enabled/><w:checkBox><w:sizeAuto/><w:default w:val=\"{on}\"/></w:checkBox></w:ffData>"),
    };
    assert!(content(&with_object(field(0), None)).contains('\u{2610}'));
    assert!(content(&with_object(field(1), None)).contains('\u{2612}'));
}

#[test]
fn normals_look_is_standards_and_other_styles_undo_it() {
    let mut d = doc(vec![plain("Body").styled("Apart")]);
    let sheet = Arc::make_mut(&mut d.styles);
    let mut apart = sheet.get("Normal").unwrap().clone();
    if let Some(n) = sheet.get_mut("Normal") {
        n.para = ParaProps { align: Some(Align::Justify), ..n.para.clone() };
        n.chr.bold = Some(true);
    }
    (apart.id, apart.name, apart.based_on, apart.default) = ("Apart".into(), "Apart".into(), None, false);
    (apart.para, apart.chr) = Default::default();
    sheet.styles.push(apart);
    let s = entry(&export(&d).unwrap(), "styles.xml");
    let standard = cut(&s, "<style:style style:name=\"Standard\"", "</style:style>");
    assert!(standard.contains("fo:text-align=\"justify\"") && standard.contains("fo:font-weight=\"bold\""), "{standard}");
    let apart = cut(&s, "style:display-name=\"Apart\"", "</style:style>");
    assert!(apart.contains("fo:text-align=\"start\"") && apart.contains("fo:font-weight=\"normal\""), "{apart}");
}

#[test]
fn a_crop_is_measured_at_the_pictures_own_density() {
    // 100 x 50 pixels at 200 per inch: 36 x 18 points.
    let mut plain = Vec::new();
    image::RgbImage::new(100, 50).write_to(&mut std::io::Cursor::new(&mut plain), image::ImageFormat::Png).unwrap();
    let mut body = [&b"pHYs"[..], &7874u32.to_be_bytes(), &7874u32.to_be_bytes(), &[1]].concat();
    let crc = body.iter().fold(!0u32, |c, b| (0..8).fold(c ^ u32::from(*b), |c, _| (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())));
    body.extend((!crc).to_be_bytes());
    let png = |with: bool| {
        // After the signature and the header.
        let (head, rest) = plain.split_at(33);
        let phys = if with { [&9u32.to_be_bytes()[..], &body].concat() } else { Vec::new() };
        [head, &phys, rest].concat()
    };
    let near = |a: Option<(f32, f32)>, b: (f32, f32)| a.is_some_and(|a| (a.0 - b.0).abs() < 0.1 && (a.1 - b.1).abs() < 0.1);
    use crate::text::body::drawing::{crop_fractions, original_size};
    assert!(near(original_size(&png(true)), (36.0, 18.0)) && near(original_size(&png(false)), (75.0, 37.5)));
    let crop = crop_fractions([0.0, 0.0, 0.0, 9.0], &png(true));
    assert!((crop[0] - 0.25).abs() < 0.01, "{crop:?}");
    // Cut short: no density, no panic.
    for n in 0..png(true).len() {
        let _ = original_size(&png(true)[..n]);
    }
}
