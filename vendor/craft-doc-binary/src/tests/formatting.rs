//! What a file says of its paragraphs, tables, sections and settings beyond the plain formatting:
//! one original synthetic document from [MS-DOC] 2.6 (the sprms) and 2.7 (the `Dop`), built with
//! the `StructSpec` compound-file builder.

use craft_wordmodel::para::{Anchor, FloatAlign};
use craft_wordmodel::{Document, Rgb, Settings};

use super::{grpprl, one_section, sprm_cb, struct_doc};
use crate::read;

/// `itcMac` cells between `edges` (twips), with no more to say of them.
fn def_table(edges: &[i16]) -> Vec<u8> {
    let cells = edges.len() - 1;
    let mut op = vec![cells as u8];
    op.extend(edges.iter().flat_map(|e| e.to_le_bytes()));
    op.extend(std::iter::repeat_n(0, 20 * cells));
    let mut out = 0xD608u16.to_le_bytes().to_vec();
    out.extend((op.len() as u16 + 1).to_le_bytes());
    out.extend(op);
    out
}

/// A `Dop` that differs from Word's own in what the reader takes.
fn dop() -> Vec<u8> {
    let mut dop = vec![0u8; 544];
    dop[0] = 1; // even pages have their own headers
    dop[5] = 1 << 3; // capitals may be hyphenated
    dop[10..12].copy_from_slice(&567u16.to_le_bytes());
    dop[14..16].copy_from_slice(&360u16.to_le_bytes());
    dop[512] = 0b1100; // no HTML-style spacing, no line grid in tables
    dop
}

fn sample() -> Document {
    let i = |v: i16| v.to_le_bytes();
    let shaded = [
        // Automatic space before, a style's keep with next turned off, and a 10% pattern.
        grpprl(&[(0xA413, &i(100)), (0x245B, &[1]), (0x2406, &[0]), (0x246D, &[1])]),
        sprm_cb(0xC64D, &[0, 0, 0, 0xFF, 0, 0, 0, 0xFF, 3, 0]),
    ]
    .concat();
    // At the right margin, one twip down, with text around.
    let framed = grpprl(&[(0x261B, &[0x60]), (0x8418, &i(-8)), (0x8419, &i(1)), (0x2423, &[2])]);
    let in_cell = grpprl(&[(0x2416, &[1]), (0x6649, &1i32.to_le_bytes()), (0x261B, &[0x60]), (0x8419, &i(181))]);
    let row = [
        grpprl(&[(0x2416, &[1]), (0x2417, &[1]), (0x6649, &1i32.to_le_bytes()), (0x9601, &i(-108)), (0x9602, &i(108))]),
        def_table(&[-216, 2784, 5784]),
        grpprl(&[(0x360D, &[0x60]), (0x940E, &i(-4)), (0x940F, &i(181)), (0x9410, &i(180)), (0x941E, &i(180))]),
        // The first cell's left margin, 10 pt.
        sprm_cb(0xD632, &[0, 1, 2, 3, 200, 0]),
    ]
    .concat();
    let section = [grpprl(&[(0x500B, &i(1)), (0x900C, &i(400))]), sprm_cb(0xD234, &[0, 0, 255, 0, 8, 1, 24, 0])].concat();
    let mut spec = one_section(
        "Shaded\rNumber\rone\r\u{7}\u{7}\u{7}\u{C}\rEnd\r",
        section,
        vec![(0, 0, shaded), (7, 0, framed), (14, 0, in_cell), (20, 0, row), (21, 0, Vec::new())],
    );
    // Welsh, and text not to be checked.
    spec.chpx_runs = vec![
        (
            0,
            [
                grpprl(&[(0x486D, &0x0400u16.to_le_bytes()), (0x4873, &0x0452u16.to_le_bytes()), (0x0875, &[1])]),
                sprm_cb(0xCA71, &[0, 0, 0, 0xFF, 1, 2, 3, 0, 0, 0]),
            ]
            .concat(),
        ),
        (7, Vec::new()),
    ];
    spec.extra_pairs = vec![(31, dop())];
    read(&struct_doc(&spec)).expect("original DOC opens")
}

#[test]
fn paragraphs_keep_their_shading_language_spacing_and_frame() {
    let doc = sample();
    let p = doc.body[0].as_para().unwrap();
    assert_eq!(p.props.shading, Some(Rgb(229, 229, 229)));
    assert_eq!((p.props.space_before_auto, p.props.keep_next, p.props.contextual_spacing), (Some(true), Some(false), Some(true)));
    let run = &p.runs[0].props;
    assert_eq!((run.lang.as_deref(), run.no_proof, run.shading), (Some("cy-GB"), Some(true), Some(Rgb(1, 2, 3))));
    let frame = doc.body[1].as_para().unwrap().props.frame.clone().expect("in a frame");
    assert_eq!((frame.h_anchor.as_str(), frame.v_anchor.as_str(), frame.wrap.as_str()), ("margin", "text", "around"));
    assert_eq!((frame.x_align.as_deref(), frame.y, frame.y_align), (Some("right"), 0.0, None));
}

#[test]
fn a_table_keeps_its_place_its_margins_and_its_empty_lines() {
    let doc = sample();
    let t = doc.body[2].as_table().unwrap();
    // `sprmTDxaLeft` places the first cell's text, half the gap in from its edge.
    let edge = -108.0 / 20.0 - 5.4;
    assert_eq!(t.props.indent, Some(edge + 10.0));
    assert_eq!(t.props.cell_margins, Some([0.0, 5.4, 0.0, 5.4]));
    assert_eq!(t.rows[0].cells[0].props.partial_margins, Some([None, Some(10.0), None, None]));
    let float = t.props.float.expect("it floats");
    assert_eq!((float.h_rel, float.v_rel, float.h_align, float.y), (Anchor::Margin, Anchor::Paragraph, Some(FloatAlign::Center), 9.0));
    assert_eq!(float.dist, [9.0, 0.0, 9.0, 0.0]);
    // The cell mark ends an empty paragraph below "one"; the paragraphs aren't in frames too.
    assert_eq!(t.rows[0].cells.iter().map(|c| c.blocks.len()).collect::<Vec<_>>(), [2, 1]);
    assert!(t.rows[0].cells[0].blocks.iter().all(|b| b.as_para().unwrap().props.frame.is_none()));
}

#[test]
fn a_section_keeps_its_columns_and_borders() {
    let s = sample().last_section;
    assert_eq!((s.columns.count, s.columns.space), (2, 20.0));
    let borders = s.page_borders.expect("a border");
    assert_eq!(borders.top.map(|b| (b.color, b.space)), Some((Some(Rgb(0, 0, 255)), 24.0)));
    assert_eq!(borders.left, None);
}

#[test]
fn the_documents_settings_are_read() {
    let s = sample().settings;
    assert!(s.even_odd_headers && s.sum_paragraph_spacing && s.split_page_break_mark && s.hyphenate_caps);
    assert!(!s.mirror_margins && !s.track_changes && !s.auto_hyphenation && !s.adjust_line_height_in_table);
    assert_eq!(s.default_tab, 567.0 / 20.0);
    // One cut short says nothing.
    let mut untouched = Settings::default();
    crate::dop::read(&dop()[..40], &mut untouched);
    assert_eq!(untouched.default_tab, Settings::default().default_tab);
    assert!(!untouched.even_odd_headers);
}

/// A table inside another's cell is a table there, with the paragraph after it in the cell.
#[test]
fn a_table_inside_a_cell_stays_a_table() {
    let at = |depth: i32, more: &[(u16, &[u8])]| [grpprl(&[(0x2416, &[1]), (0x6649, &depth.to_le_bytes())]), grpprl(more)].concat();
    let inner_end = [at(2, &[(0x244B, &[1]), (0x244C, &[1])]), def_table(&[0, 1000, 2000])].concat();
    let outer_end = [at(1, &[(0x2417, &[1])]), def_table(&[0, 4000])].concat();
    let spec = one_section(
        "Above\ra\rb\r\rBelow\u{7}\u{7}End\r",
        Vec::new(),
        vec![(0, 0, at(1, &[])), (6, 0, at(2, &[(0x244B, &[1])])), (10, 0, inner_end), (11, 0, at(1, &[])), (17, 0, outer_end), (18, 0, Vec::new())],
    );
    let doc = read(&struct_doc(&spec)).expect("opens");
    assert_eq!(doc.body.len(), 2, "a table and the text after it");
    let outer = doc.body[0].as_table().unwrap();
    assert_eq!((outer.rows.len(), outer.rows[0].cells.len()), (1, 1));
    let cell = &outer.rows[0].cells[0].blocks;
    let text = |b: &craft_wordmodel::Block| b.as_para().map(|p| p.text.clone());
    assert_eq!((text(&cell[0]).as_deref(), text(&cell[2]).as_deref()), (Some("Above"), Some("Below")));
    let inner = cell[1].as_table().unwrap();
    assert_eq!(inner.rows.len(), 1);
    assert_eq!(inner.rows[0].cells.iter().map(|c| text(&c.blocks[0]).unwrap()).collect::<Vec<_>>(), ["a", "b"]);
}

/// Word splits a row that only has Word 97's mark not to.
#[test]
fn only_the_current_mark_keeps_a_row_whole() {
    let cant_split = |marks: &[(u16, &[u8])]| crate::table::decode(&grpprl(marks)).cant_split;
    assert!(!cant_split(&[(0x3403, &[1])]));
    assert!(cant_split(&[(0x3403, &[1]), (0x3466, &[1])]));
}
