//! Leaf: what a document read from an RTF file has after it is saved as RTF and read again.

use super::*;
use craft_wordmodel::legacy_form::LegacyForm;
use craft_wordmodel::props::{LineSpacing, TabAlign, TabLeader, Underline};
use craft_wordmodel::section::{NotePos, NoteRestart, NumFormat};

/// `rtf` inside a file with two fonts and three colours, as read and as read once saved.
fn both(rtf: &str) -> [Document; 2] {
    let head = r"{\rtf1\ansi\deff0{\fonttbl{\f0 Arial;}{\f1 Georgia;}{\f2\fcharset2 Symbol;}}{\colortbl;\red255\green0\blue0;\red0\green0\blue255;}";
    let doc = import(format!("{head}{rtf}}}").as_bytes()).unwrap();
    let again = import(export(&doc).as_bytes()).unwrap();
    [doc, again]
}

fn paras(d: &Document) -> Vec<&Paragraph> {
    d.body.iter().filter_map(|b| b.as_para()).collect()
}

/// Each paragraph as it shows, and each run.
fn shown(d: &Document) -> Vec<String> {
    let mut out = Vec::new();
    for p in paras(d) {
        let mut r = d.styles.resolve_para(&p.props);
        // The ids of lists are each document's own.
        let level = r.numbering.take().and_then(|n| d.numbering.level(n.num, n.level)).map(|l| (l.format, l.start, l.text.clone(), l.indent));
        out.push(format!("{r:?} {level:?}"));
        for (range, c) in p.run_ranges() {
            out.push(format!("{} {:?}", &p.text[range], d.styles.resolve_char(p.props.style.as_deref(), c)));
        }
    }
    out
}

const STYLES: &str = r"{\stylesheet{\ql\f0\fs24 \snext0 Normal;}
{\s1\qc\sb240\keepn\b\f1\fs32\cf1 \sbasedon0\snext0 heading 1;}
{\s5\li720\tx1440\i\f0\fs24 \sbasedon0\snext5 Aside;}
{\*\cs12 \additive \b\cf2 Strong word;}}";

/// A paragraph keeps its style and only what it says otherwise, also when that is to have less.
#[test]
fn text_keeps_its_style_and_its_own_changes() {
    let [doc, again] = both(&format!(
        r"{STYLES}\pard\plain \s1\qc\sb240\keepn \b\f1\fs32\cf1 As the style\par
\pard\plain \s1\ql\sb240\keepn \f1\fs32\cf1 Not bold {{\b\i both}}\par
\pard\plain \s5\li720 \f0\fs24 Upright, no stop {{\cs12\b\cf2 strong}}\par}}"
    ));
    for d in [&doc, &again] {
        let p = paras(d);
        assert_eq!(p[0].props.style.as_deref(), Some("Heading1"));
        assert!(p[0].runs[0].props.is_empty(), "{:?}", p[0].runs[0].props);
        assert_eq!((p[0].props.align, p[0].props.space_before), (None, None));
        assert_eq!(p[1].props.align, Some(Align::Left));
        assert_eq!(p[1].runs[0].props.bold, Some(false));
        assert_eq!((p[1].runs[1].props.bold, p[1].runs[1].props.italic), (None, Some(true)));
        let aside = d.styles.get(p[2].props.style.as_deref().unwrap()).unwrap();
        assert_eq!(aside.name, "Aside");
        assert!(d.styles.resolve_para(&p[2].props).tabs.is_empty(), "the style's stop is cleared");
        let strong = p[2].runs.last().unwrap();
        assert_eq!(strong.props.style.as_deref().and_then(|s| d.styles.get(s)).map(|s| s.name.as_str()), Some("Strong word"));
        assert!(!d.styles.resolve_char(p[2].props.style.as_deref(), &strong.props).italic);
    }
    assert_eq!(shown(&doc), shown(&again));
}

/// Formatting that the flow of the other text formats has no place for.
#[test]
fn the_look_of_text_survives_a_save() {
    let [doc, again] = both(
        r"\pard\plain\f0\fs24\tqr\tldot\tx5000\tqdec\tx6000\keep\sl-300\slmult0\cbpat1 {\uldb\ulc1 a}{\caps b}{\scaps c}{\expnd8\expndtw40 d}{\charscalex80 e}{\embo f}{\up9\super g}{\chbrdr\brdrs\brdrw10 h}\par
\pard\plain\f0\fs24\pvpg\phpg\posx1000\posy2000\absw3000 Framed\par
\pard\plain\f0\fs24\shading2500\cfpat2\cbpat1 Shaded\par
\pard\plain After\par",
    );
    assert_eq!(shown(&doc), shown(&again));
    let p = paras(&doc);
    let (r, chr) = (doc.styles.resolve_para(&p[0].props), |i: usize| doc.styles.resolve_char(None, &p[0].runs[i].props));
    assert_eq!((r.tabs[0].align, r.tabs[0].leader, r.tabs[1].align), (TabAlign::Right, TabLeader::Dot, TabAlign::Decimal));
    assert!(r.keep_lines && matches!(r.line_spacing, LineSpacing::Exactly(_)));
    assert_eq!((chr(0).underline, chr(0).underline_color), (Underline::Double, Some(Rgb(255, 0, 0))));
    assert!(chr(6).position > 0.0 && chr(6).vert_align == craft_wordmodel::props::VertAlign::Superscript);
    assert!(p[1].props.frame.is_some() && p[2].props.frame.is_none() && p[3].props.frame.is_none());
    // A quarter of blue over red.
    assert!(matches!(p[2].props.shading, Some(Rgb(r, 0, b)) if r > b && b > 0), "{:?}", p[2].props.shading);
}

/// Right-to-left text has the font and size that come last, and keeps its direction.
#[test]
fn right_to_left_text_survives_a_save() {
    let [doc, again] = both(r"\pard\plain\rtlpar {\ltrch\fcs0\af0\afs20 \rtlch\fcs1\f1\fs32 \u1513?\u1500?}{\rtlch\fcs1\af1\afs40 \ltrch\fcs0\f0\fs24 left}\par");
    for d in [&doc, &again] {
        let p = paras(d)[0];
        let run = |i: usize| d.styles.resolve_char(None, &p.runs[i].props);
        assert_eq!((run(0).rtl, run(0).complex().font.as_str(), run(0).complex().size), (true, "Georgia", 16.0));
        assert_eq!((run(1).rtl, run(1).font.as_str(), run(1).size), (false, "Arial", 12.0));
    }
}

/// Lists with a table, and the numbering that Word 6 wrote in each paragraph.
#[test]
fn lists_survive_a_save() {
    let level = |nfc: u8, text: &str, li: i32| format!(r"{{\listlevel\levelnfc{nfc}\levelstartat3{{\leveltext{text};}}{{\levelnumbers\'01;}}\fi-360\li{li}}}");
    let table = format!(r"{{\*\listtable{{\list{}{}\listid7}}}}{{\*\listoverridetable{{\listoverride\listid7\listoverridecount0\ls1}}}}", level(0, r"\'02\'00)", 720), level(23, r"\'01\u8226?", 1440));
    let [doc, again] = both(&format!(
        r"{table}\pard\plain\f0\fs24\ls1\ilvl0\fi-360\li720 {{\listtext 3)\tab}}Three\par
\pard\plain\f0\fs24\ls1\ilvl1\fi-360\li1440 {{\listtext x\tab}}Dot\par
\pard\plain\f0\fs24{{\pntext 1.\tab}}{{\*\pn\pnlvlbody\pndec\pnstart1\pnindent360{{\pntxta .}}}}\fi-360\li360 Old one\par
{{\pntext 2.\tab}}Old two\par"
    ));
    assert_eq!(shown(&doc), shown(&again));
    let p = paras(&doc);
    let at = |i: usize| p[i].props.numbering.and_then(|n| doc.numbering.level(n.num, n.level)).map(|l| (l.format, l.start, l.text.as_str()));
    assert_eq!(at(0), Some((NumFormat::Decimal, 3, "%1)")));
    assert_eq!(at(1).map(|l| l.0), Some(NumFormat::Bullet));
    assert_eq!(at(2), Some((NumFormat::Decimal, 1, "%1.")));
    assert_eq!(p[2].props.numbering, p[3].props.numbering, "the same list goes on");
    assert_eq!(p[2].plain_text().trim(), "Old one");
}

/// Entries of an index and of a table of contents, in their own groups or as fields.
#[test]
fn entries_are_kept_as_fields() {
    let [doc, again] = both(
        r#"\pard\plain\f0\fs24 A{\v{\xe {\b Cats}\:{"Big" ones}\bxe{\*\txe See dogs}}}B{\v {\tc Part\tcf66\tcl2}}C{\v{\field{\*\fldinst {XE "Dogs"}}}}D\par"#,
    );
    for d in [&doc, &again] {
        let p = paras(d)[0];
        let fields: Vec<&str> = p.objects.iter().filter_map(|o| if let InlineObject::Field { instr, .. } = o { Some(instr.as_str()) } else { None }).collect();
        assert_eq!(fields, [r#"XE "Cats:\"Big\" ones" \t "See dogs" \b"#, r#"TC "Part" \f B \l "2""#, r#"XE "Dogs""#]);
        assert_eq!(p.text.chars().filter(char::is_ascii_alphabetic).collect::<String>(), "ABCD");
    }
}

#[test]
fn form_fields_keep_their_options() {
    let field = |name: &str, form: &str, result: &str| format!(r"{{\field{{\*\fldinst {{{name} }}{{\*\formfield{{{form}}}}}}}{{\fldrslt {result}}}}} ");
    let [doc, again] = both(&format!(
        r"\pard\plain\f0\fs24 {}{}{}\par",
        field("FORMCHECKBOX", r"\fftype1\ffres1\ffsize1\ffhps28\ffdefres0{\*\ffname Tick}{\*\ffhelptext Say \'22yes\'22 & go}\ffownhelp1", ""),
        field("FORMTEXT", r"\fftype0\ffmaxlen9{\*\ffname Who}{\*\ffdeftext Ann}", "Bea"),
        field("FORMDROPDOWN", r"\fftype2\ffres1\ffhaslistbox1\ffdefres0{\*\ffname Pick}{\*\ffl One}{\*\ffl Two <2>}", "")
    ));
    for d in [&doc, &again] {
        let form = |i: usize| {
            let mut of = paras(d)[0].objects.iter().filter_map(|o| if let InlineObject::FieldStart { form, .. } = o { Some(form.clone()) } else { None });
            of.nth(i).unwrap()
        };
        assert_eq!(LegacyForm::parse(&form(0)), Some(LegacyForm::CheckBox { name: "Tick".into(), checked: true, size: Some(14.0) }));
        assert!(form(0).contains("Say &quot;yes&quot; &amp; go"), "{}", form(0));
        assert_eq!(LegacyForm::parse(&form(1)), Some(LegacyForm::Text { name: "Who".into(), max_len: Some(9) }));
        assert_eq!(LegacyForm::parse(&form(2)).unwrap().shown_text(), Some("Two <2>"));
    }
    assert!(paras(&again)[0].plain_text().contains("Bea"));
}

/// Where notes go and how they are numbered, in the document and in a section.
#[test]
fn the_options_of_notes_survive_a_save() {
    let [doc, again] = both(r"\ftnbj\ftnnalc\ftnrestart\aendnotes\aftnstart4\sectd\sftnbj\sftnnruc\sftnstart2 \pard\plain\f0\fs24 A{\super\chftn}{\footnote{\super\chftn} N\par}\par");
    for d in [&doc, &again] {
        let s = &d.settings;
        assert_eq!((s.footnote_format, s.footnote_pr.num_restart), (NumFormat::LowerLetter, Some(NoteRestart::EachSect)));
        assert_eq!((s.endnote_format, s.endnote_pr.pos, s.endnote_pr.num_start), (NumFormat::Decimal, Some(NotePos::SectEnd), Some(4)));
        let own = d.note_options(&d.last_section, false);
        assert_eq!((own.num_fmt, own.num_start), (NumFormat::UpperRoman, 2));
    }
}

/// The properties of the document, those Leaf shows and the others.
#[test]
fn properties_survive_a_save() {
    let [doc, again] = both(
        r"{\info{\title T}{\category Reports}{\operator Bea}{\*\company Us \'26 Co;}{\manager Eve}}{\*\userprops {\propname Case}\proptype30{\staticval A\'e9}{\propname Copies}\proptype3{\staticval 7}{\propname Done}\proptype11{\staticval 1}}{\*\docvar {which}{the \{value\}}}\pard x\par",
    );
    for d in [&doc, &again] {
        assert_eq!((d.core.category.as_str(), d.core.last_modified_by.as_str()), ("Reports", "Bea"));
        let props: Vec<_> = d.custom_props.iter().map(|p| (p.name.as_str(), p.kind.as_str(), p.value.as_str())).collect();
        assert_eq!(props, [("Case", "lpwstr", "Aé"), ("Copies", "i4", "7"), ("Done", "bool", "true")]);
        let out = export(d);
        for group in [r"{\company Us & Co", r"{\manager Eve}", r"{\*\docvar {which}{the \{value\}}}"] {
            assert!(out.contains(group), "{group}: {}", &out[..900.min(out.len())]);
        }
    }
}

/// The page's colour and the watermark, which goes in the headers.
#[test]
fn the_page_keeps_its_background() {
    for header in ["", r"{\header \pard\plain\f0\fs20 Top\par}"] {
        let [mut doc, _] = both(&format!(r"\sectd{header}\pard\plain\f0\fs24 x\par"));
        doc.settings.page_color = Some(Rgb(250, 240, 200));
        doc.settings.watermark = Some(craft_wordmodel::Watermark { text: "Draft é".into(), font: "Georgia".into(), ..Default::default() });
        let again = import(export(&doc).as_bytes()).unwrap();
        assert_eq!(again.settings.page_color, doc.settings.page_color);
        let (a, b) = (doc.settings.watermark.unwrap(), again.settings.watermark.clone().unwrap());
        assert_eq!((&a.text, &a.font, a.color, a.diagonal, a.semitransparent), (&b.text, &b.font, b.color, b.diagonal, b.semitransparent));
        let text = again.last_section.headers.default.and_then(|id| again.parts.get(&id)).map(|p| p.blocks.len());
        assert_eq!(text, Some(1), "no empty line is added");
    }
}

/// What isn't read is counted, and what is isn't.
#[test]
fn what_is_left_out_is_counted() {
    let count = |body: &str| unread(format!(r"{{\rtf1\ansi {body}\par}}").as_bytes()).unwrap();
    assert_eq!(count(r"{\field{\*\fldinst DATE}{\fldrslt today}}{\v\xe{Cat}}{\pict\pngblip}"), Unread::default());
    assert_eq!(count(r"{\pict\macpict 00112233}").pictures, 1);
    assert_eq!(count(r"{\*\shppict{\pict\pngblip 00112233}}{\nonshppict{\pict\pngblip 00112233}}").pictures, 1);
    assert_eq!(count(r"{\mmath{\*\mmathPict x}}{\*\mmath{\*\moMath x}}").equations, 1);
    assert_eq!(count(r"{\object\objocx{\*\objdata 0105}{\result x}}").form_fields, 1);
    assert_eq!(count(r"{\object\objautlink{\*\objdata 0105}{\result x}}").embedded, 1);
    assert_eq!(count(r"{\header {\footnote lost}}").notes, 1);
}

/// A number longer than any real one is the word's, not text after it.
#[test]
fn a_long_number_is_all_of_the_words() {
    let d = import(br"{\rtf1\ansi\bliptag1152653793457 x\par}").unwrap();
    assert_eq!(paras(&d)[0].plain_text(), "x");
}

/// An embedded file goes back in the file as it was, with its program and its picture.
#[test]
fn embedded_files_survive_a_save() {
    let mut file = craft_cfb::Writer::new(craft_cfb::Version::V3);
    file.stream(craft_cfb::Writer::ROOT, "Workbook", vec![7; 5_000]).unwrap();
    let data = file.finish();
    let mut ole: Vec<u8> = [0x0501_u32, 2, 14].iter().flat_map(|v| v.to_le_bytes()).collect();
    ole.extend(b"Excel.Sheet.8\0");
    ole.extend([0, 0, data.len() as u32].iter().flat_map(|v| v.to_le_bytes()));
    ole.extend(&data);
    let hex = |b: &[u8]| b.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let wmf = "010009000003110000000000050000000000050000000b0200000000050000000c0210001000030000000000";
    let [doc, again] = both(&format!(
        r"\pard\plain\f0\fs24 {{\object\objemb{{\*\objclass Excel.Sheet.8}}{{\*\objdata {}}}{{\result {{\pict\wmetafile8\picwgoal400\pichgoal400 {wmf}}}}}}}\par",
        hex(&ole)
    ));
    for d in [&doc, &again] {
        let ole = paras(d)[0].objects.iter().find_map(|o| if let InlineObject::Image { ole, .. } = o { ole.as_deref() } else { None }).expect("the file");
        assert!(ole.xml.contains("Excel.Sheet.8"), "{}", ole.xml);
        let kept = ole.refs.iter().filter_map(|r| d.passthrough.get(&r.target)).any(|b| b.windows(5_000).any(|w| w == vec![7; 5_000]));
        assert!(kept, "its contents");
    }
}
