//! Which equations of real documents can be changed, and whether changing them loses anything.
//! `equation_audit FILE…` adds `+z` to each one, saves, reads the file again and prints a line
//! per equation. How to use it: docs/EQUATIONS.md.
use serde_json::json;
use std::{path::Path, time::Instant};
use wordcraft_doc::{InlineObject, Pos, math::Math};
use wordcraft_engine::{Session, io};
use wordcraft_gnome::equations::{self, Notation};

fn all(s: &Session) -> Vec<(Pos, Math)> {
    let mut found = Vec::new();
    for story in s.doc.shown_stories() {
        for path in s.doc.para_paths(story) {
            let Some(p) = s.doc.para(story, &path) else {
                continue;
            };
            for off in p.object_offsets() {
                if let Some(InlineObject::Equation { math, .. }) = p.object_at(off) {
                    let path = path.clone();
                    found.push((Pos { story, path, off }, math.clone()));
                }
            }
        }
    }
    found
}

fn main() {
    let (mut total, mut latex, mut unicode, mut same) = (0, 0, 0, 0);
    for file in std::env::args().skip(1) {
        let Ok(mut s) = wordcraft_gnome::open_document(Path::new(&file)) else {
            println!("{}", json!({"file": file, "opened": false}));
            continue;
        };
        let before = all(&s);
        let mut expected = Vec::new();
        for (pos, math) in &before {
            total += 1;
            s.run("caret.set", &json!({"pos": pos})).unwrap();
            let start = Instant::now();
            let Some(equation) = equations::target(&s) else {
                println!("{}", json!({"file": file, "found": false}));
                continue;
            };
            let read = start.elapsed().as_micros() as u64;
            latex += usize::from(equation.latex.is_some());
            unicode += usize::from(equation.unicode.is_some());
            let mut line = json!({"file": file, "latex": equation.latex,
                "unicode": equation.unicode, "microseconds": read});
            if let Some(text) = &equation.latex {
                let longer = format!("{text}+z");
                let changed = equations::apply(&mut s, &longer, Notation::Latex, equation.display);
                line["changed"] = json!(changed.is_ok());
                // All that was there is still there, with its sizes and its brackets.
                let after = equations::target(&s).map(|e| e.pos).unwrap();
                let now = all(&s)
                    .into_iter()
                    .find(|(pos, _)| *pos == after)
                    .unwrap()
                    .1;
                let size = math.nodes.len();
                line["kept"] = json!(now.nodes[..size - 1] == math.nodes[..size - 1]);
                expected.push(now.nodes);
            } else {
                expected.push(math.nodes.clone());
            }
            println!("{line}");
        }
        let bytes = io::save_bytes("copy.docx", &s.doc).unwrap();
        let copy = Session::new(io::open_bytes("copy.docx", &bytes).unwrap());
        let read: Vec<_> = all(&copy).into_iter().map(|(_, math)| math.nodes).collect();
        same += read.iter().zip(&expected).filter(|(a, b)| a == b).count();
    }
    println!(
        "{}",
        json!({"equations": total, "latex": latex, "unicode": unicode, "same after saving": same})
    );
}
