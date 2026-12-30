//! Types in real documents and checks that drawing only what each edit changes gives the page
//! that drawing it whole does. `page_updates SHARD OF FILE...` prints one line per problem.
use std::collections::HashMap;
use wordcraft_doc::StoryRef;
use wordcraft_gnome::editing::{self, Edit};
use wordcraft_gnome::{
    PageUpdate, ShownPage, open_document, render_page_screen, selection, update_page_screen,
};

#[derive(Default)]
struct Totals {
    documents: usize,
    updates: usize,
    same: usize,
    rows: usize,
    whole: usize,
    off_by_one: usize,
    different: usize,
}

fn check(path: &str, totals: &mut Totals) -> Result<(), String> {
    let mut session = open_document(std::path::Path::new(path))?;
    let mut shown: HashMap<usize, (ShownPage, Vec<u8>)> = HashMap::new();
    let paths = session.doc.para_paths(StoryRef::Body);
    let scale = if totals.documents % 2 == 0 { 1.0 } else { 1.37 };
    let dark = totals.documents % 5 == 0;
    for at in [0, paths.len() / 2, paths.len().saturating_sub(1)] {
        let Some(paragraph) = paths.get(at) else {
            continue;
        };
        let pos = wordcraft_doc::Pos {
            story: StoryRef::Body,
            path: paragraph.clone(),
            off: 0,
        };
        if selection::set_caret(&mut session, &pos, false).is_err() {
            continue;
        }
        let edits = [
            None,
            Some(Edit::Insert("a".into())),
            Some(Edit::Insert("Ñg jy".into())),
            Some(Edit::Paragraph),
            Some(Edit::Backspace),
            Some(Edit::Backspace),
            Some(Edit::Undo),
        ];
        for edit in edits {
            if let Some(edit) = edit
                && editing::apply(&mut session, edit).is_err()
            {
                continue;
            }
            let layout = session.layout();
            let page = layout
                .caret_on(&session.sel.focus, session.page_hint)
                .map_or(0, |c| c.page);
            for page in [page, page + 1] {
                if page >= layout.pages.len() {
                    continue;
                }
                let Ok(fresh) = render_page_screen(&mut session, page, scale, dark) else {
                    continue;
                };
                let old = shown.remove(&page);
                let (now, update) = update_page_screen(
                    &mut session,
                    page,
                    scale,
                    dark,
                    old.as_ref().map(|o| &o.0),
                )?;
                totals.updates += 1;
                let described = match &update {
                    PageUpdate::Same => "same".to_owned(),
                    PageUpdate::Rows(first, image) => format!("rows {first}+{}", image.height),
                    PageUpdate::Whole(_) => "whole".to_owned(),
                };
                let pixels = match (update, old) {
                    (PageUpdate::Same, Some((_, pixels))) => {
                        totals.same += 1;
                        pixels
                    }
                    (PageUpdate::Rows(first, image), Some((_, mut pixels))) => {
                        totals.rows += 1;
                        let at = first as usize * image.width as usize * 4;
                        pixels[at..at + image.rgba.len()].copy_from_slice(&image.rgba);
                        pixels
                    }
                    (PageUpdate::Whole(image), _) => {
                        totals.whole += 1;
                        image.rgba
                    }
                    _ => return Err("rows without a raster".into()),
                };
                if pixels.len() != fresh.rgba.len() {
                    totals.different += 1;
                    println!("SIZE {path} page {page}");
                } else if pixels != fresh.rgba {
                    let most = pixels
                        .iter()
                        .zip(&fresh.rgba)
                        .map(|(a, b)| a.abs_diff(*b))
                        .max()
                        .unwrap_or(0);
                    if most <= 1 {
                        totals.off_by_one += 1;
                    } else {
                        totals.different += 1;
                        let n = pixels
                            .iter()
                            .zip(&fresh.rgba)
                            .filter(|(a, b)| a.abs_diff(**b) > 1)
                            .count();
                        let rows: Vec<usize> = pixels
                            .chunks(fresh.width as usize * 4)
                            .zip(fresh.rgba.chunks(fresh.width as usize * 4))
                            .enumerate()
                            .filter(|(_, (a, b))| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 1))
                            .map(|(i, _)| i)
                            .collect();
                        println!(
                            "DIFFERENT {path} page {page} by {most} in {n} values, rows {:?} to {:?} of {} at {scale}, {described}",
                            rows.first(),
                            rows.last(),
                            fresh.height
                        );
                    }
                }
                shown.insert(page, (now, pixels));
            }
        }
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (shard, of): (usize, usize) = (args[0].parse().unwrap(), args[1].parse().unwrap());
    let mut totals = Totals::default();
    for path in args[2..].iter().skip(shard).step_by(of) {
        let done =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(path, &mut totals)));
        totals.documents += 1;
        match done {
            Ok(Ok(())) => {}
            Ok(Err(e)) => println!("ERROR {path}: {e}"),
            Err(_) => println!("PANIC {path}"),
        }
    }
    println!(
        "TOTAL documents {} updates {} same {} rows {} whole {} off-by-one {} different {}",
        totals.documents,
        totals.updates,
        totals.same,
        totals.rows,
        totals.whole,
        totals.off_by_one,
        totals.different
    );
}
