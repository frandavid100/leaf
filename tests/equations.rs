use serde_json::json;
use wordcraft_doc::{
    Document, InlineObject, Pos, StoryRef,
    math::{self, MNode, MRun, MScr, Math},
};
use wordcraft_engine::Session;
use wordcraft_gnome::{
    equations::{self, Notation::*},
    open_document, pdf_export, saving,
};

/// The places of the equations of the body.
fn places(s: &Session) -> Vec<Pos> {
    let body = StoryRef::Body;
    let mut places = Vec::new();
    for path in s.doc.para_paths(body) {
        let Some(p) = s.doc.para(body, &path) else {
            continue;
        };
        places.extend(
            p.object_offsets()
                .into_iter()
                .filter(|off| matches!(p.object_at(*off), Some(InlineObject::Equation { .. })))
                .map(|off| Pos {
                    story: body,
                    path: path.clone(),
                    off,
                }),
        );
    }
    places
}

fn math_at(s: &Session, pos: &Pos) -> Math {
    match s.doc.para_at(pos).unwrap().object_at(pos.off).unwrap() {
        InlineObject::Equation { math, .. } => math.clone(),
        _ => unreachable!(),
    }
}

/// A document with an equation as a file brings it, and the caret on it.
fn imported(nodes: Vec<MNode>, omml: &str) -> Session {
    let mut s = Session::new(Document::from_text("Original equation and text"));
    equations::apply(&mut s, "x", UnicodeMath, false).unwrap();
    let pos = equations::target(&s).unwrap().pos;
    let p = s.doc.para_mut(pos.story, &pos.path).unwrap();
    if let InlineObject::Equation { math, .. } = p.object_at_mut(pos.off).unwrap() {
        (math.nodes, math.omml) = (nodes, omml.into());
    }
    p.touch();
    s.touch();
    s
}

#[test]
fn an_equation_is_written_changed_undone_and_saved() {
    let mut s = Session::new(Document::from_text("An equation: "));
    let before = s.doc.clone();
    let depth = s.undo_depth();
    equations::apply(&mut s, "(a+b)/(c+d)+x^2+x_1+√(x)", UnicodeMath, true).unwrap();
    let equation = equations::target(&s).unwrap();
    assert!(equation.display && equation.editable());
    assert_eq!(
        equation.latex.as_deref(),
        Some("\\frac{a+b}{c+d}+x^2+x_1+\\sqrt{x}")
    );
    assert_eq!(s.undo_depth(), depth + 1);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.doc, before);
    s.run("edit.redo", &json!({})).unwrap();
    let old = s.doc.clone();
    assert!(equations::apply(&mut s, "(a+b", UnicodeMath, false).is_err());
    assert!(equations::apply(&mut s, "\\frac{a}{", Latex, false).is_err());
    assert_eq!(s.doc, old);

    let depth = s.undo_depth();
    equations::apply(&mut s, "x^3+\\sqrt{y}", Latex, false).unwrap();
    assert_eq!(s.undo_depth(), depth + 1, "one step for both changes");
    let path = std::env::temp_dir().join(format!("leaf-equation-{}.docx", std::process::id()));
    saving::save(&mut s, &path).unwrap();
    let mut copy = open_document(&path).unwrap();
    let place = places(&copy).remove(0);
    wordcraft_gnome::selection::set_caret(&mut copy, &place, false).unwrap();
    let equation = equations::target(&copy).unwrap();
    assert!(!equation.display);
    assert_eq!(equation.latex.as_deref(), Some("x^3+\\sqrt{y}"));
    pdf_export::export(&mut copy, &path.with_extension("pdf")).unwrap();
    let bytes = wordcraft_engine::io::save_bytes("copy.odt", &copy.doc).unwrap();
    let odt = wordcraft_engine::io::open_bytes("copy.odt", &bytes).unwrap();
    assert_eq!(odt, copy.doc);
    std::fs::remove_file(path.with_extension("pdf")).unwrap();
    std::fs::remove_file(path).unwrap();
}

#[test]
fn what_is_not_touched_keeps_what_latex_cannot_say() {
    // `a = (b)²` at 12 points, with a bracket that doesn't grow and a letter in another size.
    let run = |text: &str, size| {
        MNode::Run(MRun {
            size: Some(size),
            ..MRun::new(text)
        })
    };
    let script = MNode::Script {
        kind: math::ScriptKind::Sup,
        base: vec![MNode::Delim {
            beg: Some('('),
            end: Some(')'),
            sep: Some('|'),
            grow: false,
            shp_match: true,
            elems: vec![vec![run("b", 9.0)]],
        }],
        sub: vec![],
        sup: vec![run("2", 12.0)],
    };
    let mut s = imported(vec![run("a=", 12.0), script.clone()], "");
    assert_eq!(
        equations::target(&s).unwrap().latex.as_deref(),
        Some("a=(b)^2")
    );
    equations::apply(&mut s, "a=(b)^2+\\frac{c}{d}", Latex, false).unwrap();
    let pos = places(&s).remove(0);
    assert_eq!(
        math_at(&s, &pos).nodes,
        vec![
            run("a=", 12.0),
            script,
            run("+", 12.0),
            MNode::Frac {
                kind: math::FracKind::Bar,
                num: vec![run("c", 12.0)],
                den: vec![run("d", 12.0)],
            }
        ]
    );
    // Inside the bracket too.
    equations::apply(&mut s, "a=(b+1)^2+\\frac{c}{d}", Latex, false).unwrap();
    let nodes = math_at(&s, &pos).nodes;
    let MNode::Script { base, .. } = &nodes[1] else {
        panic!("{nodes:?}")
    };
    assert!(
        matches!(&base[0], MNode::Delim { grow: false, shp_match: true, elems, .. }
            if elems[0] == vec![run("b+1", 9.0)]),
        "{base:?}"
    );
}

#[test]
fn letters_in_other_alphabets_are_changed_without_losing_them() {
    let run = MRun {
        scr: MScr::DoubleStruck,
        ..MRun::new("R")
    };
    let mut s = imported(
        vec![MNode::Run(MRun::new("x∈")), MNode::Run(run.clone())],
        "",
    );
    let equation = equations::target(&s).unwrap();
    assert_eq!(equation.latex.as_deref(), Some("x\\in\\mathbb{R}"));
    assert_eq!(equation.unicode.as_deref(), Some("x∈ℝ"));
    equations::apply(&mut s, "y∈ℝ", UnicodeMath, false).unwrap();
    let pos = places(&s).remove(0);
    assert_eq!(
        math_at(&s, &pos).nodes,
        vec![MNode::Run(MRun::new("y∈")), MNode::Run(run)]
    );
}

#[test]
fn an_equation_that_text_cannot_say_is_only_kept() {
    let run = |text: &str| MNode::Run(MRun::new(text));
    let crossed = MNode::BorderBox {
        hide: [true; 4],
        strike: [true, false, false, false],
        e: vec![run("x")],
    };
    let word = "<m:oMath><m:r><m:t>x</m:t></m:r></m:oMath>";
    let tracked =
        "<m:oMath><w:del><m:r><m:t>y</m:t></m:r></w:del><m:r><m:t>x</m:t></m:r></m:oMath>";
    let marked =
        "<m:oMath><m:r><w:rPr><w:highlight w:val=\"yellow\"/></w:rPr><m:t>x</m:t></m:r></m:oMath>";
    for (nodes, omml, editable) in [
        (vec![crossed], "", false),
        (vec![run("x")], word, true),
        (vec![run("x")], tracked, false),
        (vec![run("x")], marked, false),
    ] {
        let mut s = imported(nodes, omml);
        assert_eq!(
            equations::target(&s).unwrap().editable(),
            editable,
            "{omml}"
        );
        let original = s.doc.clone();
        let changed = equations::apply(&mut s, "x^2", Latex, false);
        assert_eq!(changed.is_ok(), editable);
        assert_eq!(s.doc == original, !editable);
    }
}

#[test]
fn the_size_of_an_equation_has_a_limit_everywhere() {
    let mut s = Session::new(Document::from_text(""));
    let deep = format!("{}x{}", "\\sqrt{".repeat(60), "}".repeat(60));
    let before = s.doc.clone();
    assert!(equations::apply(&mut s, &deep, Latex, true).is_err());
    assert!(equations::apply(&mut s, &"x+".repeat(5000), Latex, true).is_err());
    assert_eq!(s.doc, before);
    for hostile in [
        "(".repeat(8000),
        "{".repeat(8000),
        "\\sin(".repeat(1600),
        "\\pmod{".repeat(1300),
    ] {
        let _ = equations::validate(&hostile, Latex);
        let _ = equations::validate(&format!("{hostile}{}", ")^2".repeat(50)), Latex);
    }
    // As deep as it gets can be saved and read again.
    let deep = format!("{}x{}", "\\frac{1}{".repeat(30), "}".repeat(30));
    equations::apply(&mut s, &deep, Latex, true).unwrap();
    let bytes = wordcraft_engine::io::save_bytes("deep.docx", &s.doc).unwrap();
    let back = wordcraft_engine::io::open_bytes("deep.docx", &bytes).unwrap();
    let back = Session::new(back);
    let pos = places(&back).remove(0);
    assert_eq!(
        math::to_linear(&math_at(&back, &pos).nodes),
        math::to_linear(&math_at(&s, &places(&s)[0]).nodes)
    );
}

#[test]
fn text_from_a_latex_document_is_taken_as_it_comes() {
    let mut s = Session::new(Document::from_text("x"));
    let mut read = |text: &str| {
        equations::apply(&mut s, text, Latex, true).map(|()| {
            let latex = equations::target(&s).unwrap().latex.unwrap();
            s.run("edit.undo", &json!({})).unwrap();
            latex
        })
    };
    for (text, same) in [
        ("$x^{2}$", "x^2"),
        ("\\[ e^{i\\pi} + 1 = 0 \\]", "e^{i\\pi}+1=0"),
        (
            "\\begin{equation}\\label{eq:a} a \\not= b % a comment\n\\end{equation}",
            "a\\ne b",
        ),
        ("{ab}_i", "{ab}_i"),
        ("{x^2}_i", "{x^2}_i"),
        ("\\sin(x)^2", "\\sin(x)^2"),
        ("{}_6^{14}C", "{}_6^{14}C"),
        ("E=mc^2\\tag{1}", "E=mc^2\\tag*{(1)}"),
        (
            "\\lim\\limits_{x\\to0}\\frac12 f'(x)",
            "\\lim_{x\\to0}\\frac{1}{2}f'(x)",
        ),
        (
            "\\begin{cases} x & \\text{if } x>0 \\\\ 0 & \\text{otherwise} \\end{cases}",
            "\\begin{cases}x & \\text{if }x>0 \\\\ 0 & \\text{otherwise}\\end{cases}",
        ),
    ] {
        assert_eq!(read(text).as_deref(), Ok(same), "{text}");
    }
    for unfinished in [
        "x^",
        "\\frac{a",
        "a}",
        "\\left(x",
        "\\begin{matrix}a",
        "⬚+1",
        " ",
        "$$",
    ] {
        assert!(read(unfinished).is_err(), "{unfinished}");
    }
    assert!(read("\\foo{x}").unwrap_err().contains("\\foo"));
}

#[test]
fn one_notation_becomes_the_other_only_when_it_says_the_same() {
    for (unicode, latex) in [
        ("(a+b)/2", "\\frac{a+b}{2}"),
        ("√(3&x)", "\\sqrt[3]{x}"),
        ("∑_(i=1)^n▒i", "\\sum_{i=1}^n i"),
        ("𝐅=m𝐚", "𝐅=m𝐚"),
    ] {
        assert_eq!(
            equations::convert(unicode, UnicodeMath, Latex).as_deref(),
            Some(latex)
        );
    }
    for latex in [
        "\\frac{1}{2}x",
        "\\sin(x)+f(x)^2",
        "\\mathbf{F}=m\\mathbf{a}",
    ] {
        let unicode = equations::convert(latex, Latex, UnicodeMath).unwrap();
        let image = |text: &str, notation| {
            let image = equations::draw(text, notation, true, 1.0).unwrap();
            (image.width, image.height)
        };
        let (a, b) = (image(latex, Latex), image(&unicode, UnicodeMath));
        assert!(
            a.0.abs_diff(b.0) <= 6 && a.1.abs_diff(b.1) <= 2,
            "{latex} {unicode} {a:?} {b:?}"
        );
    }
    // UnicodeMath has no left-aligned columns.
    let columns = "\\begin{array}{ll}a & b\\end{array}";
    assert_eq!(equations::convert(columns, Latex, UnicodeMath), None);
}

#[test]
fn the_selection_starts_an_equation() {
    let mut s = Session::new(Document::from_text("Let x^2+1 be"));
    let path = s.doc.para_paths(StoryRef::Body).remove(0);
    let at = |off| Pos {
        story: StoryRef::Body,
        path: path.clone(),
        off,
    };
    wordcraft_gnome::selection::set_caret(&mut s, &at(4), false).unwrap();
    assert_eq!(equations::selected_text(&s), None);
    wordcraft_gnome::selection::set_caret(&mut s, &at(9), true).unwrap();
    assert_eq!(equations::selected_text(&s).as_deref(), Some("x^2+1"));
    equations::apply(&mut s, "x^2+1", UnicodeMath, false).unwrap();
    assert_eq!(s.doc.para_at(&at(0)).unwrap().text, "Let \u{fffc} be");
}

#[test]
fn everything_on_offer_is_the_same_in_both_notations() {
    use wordcraft_gnome::equation_palette::groups;
    std::thread::scope(|threads| {
        for group in groups() {
            threads.spawn(move || check_group(group));
        }
    });
}

fn check_group(group: wordcraft_gnome::equation_palette::Group) {
    use wordcraft_gnome::equation_palette::{Items, sign};
    let size = |text: &str, notation| {
        equations::draw(text, notation, true, 1.0)
            .map(|image| (image.width, image.height))
            .unwrap_or_else(|e| panic!("{text}: {e:?}"))
    };
    match group.items {
        Items::Structures(items) => {
            for item in items {
                let sizes = (size(item.latex, Latex), size(item.unicode, UnicodeMath));
                assert_eq!(sizes.0, sizes.1, "{} {}", item.latex, item.unicode);
                let boxes = |text: &str| text.matches(equations::EMPTY_BOX).count();
                assert_eq!(boxes(item.latex), boxes(item.unicode), "{}", item.latex);
                // Filled in, it can be inserted, read again and written the same way.
                let filled = item.latex.replace(equations::EMPTY_BOX, "k");
                let mut s = Session::new(Document::from_text(""));
                equations::apply(&mut s, &filled, Latex, true).unwrap();
                assert!(equations::target(&s).unwrap().latex.is_some(), "{filled}");
            }
        }
        Items::Signs(rows) => {
            for name in rows.iter().copied().flatten() {
                assert!(sign(name).is_some(), "{name}");
                equations::validate(&format!("\\{name} "), Latex).unwrap();
            }
        }
    }
}

#[test]
fn a_long_equation_is_drawn_on_one_line() {
    let height = |times: usize| {
        let text = format!("x{}", "+\\frac{a}{b}".repeat(times));
        let image = equations::draw(&text, Latex, true, 2.0).unwrap();
        assert!(image.width as usize > 40 * times, "{}", image.width);
        image.height
    };
    assert_eq!(height(3), height(25));
}

#[test]
fn what_is_typed_tells_its_notation() {
    for latex in [
        "$x$",
        "\\[x\\]",
        "\\frac{a}{b}",
        "a+\\sqrt{",
        "\\begin{pmatrix}",
        "\\left(",
        "\\mathbb{R}",
    ] {
        assert!(equations::looks_like_latex(latex), "{latex}");
    }
    for either in ["", "x^2", "\\", "\\fra", "\\alpha", "\\alpha +1", "\\sum_1"] {
        assert!(!equations::looks_like_latex(either), "{either}");
    }
    assert_eq!(equations::named_sign("x\\alpha "), Some((1, 8, 'α')));
    assert_eq!(equations::named_sign("x\\beta+1"), Some((1, 6, 'β')));
    assert_eq!(equations::named_sign("x\\alpha"), None, "half written");
}

#[test]
fn a_colored_letter_keeps_its_color_when_the_rest_changes() {
    let mut s = Session::new(Document::from_text(""));
    equations::apply(&mut s, "\\textcolor{red}{x}+1", Latex, false).unwrap();
    let text = equations::target(&s).unwrap().latex.unwrap();
    assert_eq!(text, "x+1");
    equations::apply(&mut s, "x+2", Latex, false).unwrap();
    let changed = format!("{:?}", equations::target(&s).unwrap());
    assert!(changed.contains("color: Some"), "{changed}");
}
