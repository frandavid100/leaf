//! What is drawn over a page after an edit gives the page that drawing it whole does.
use wordcraft_doc::{Document, StoryRef};
use wordcraft_engine::Session;
use wordcraft_gnome::editing::{self, Edit};
use wordcraft_gnome::{PageUpdate, render_page_screen, selection, update_page_screen};

#[test]
fn typing_a_letter_draws_a_few_rows_that_complete_the_page() {
    let mut session = Session::new(Document::from_text(&"A line of text.\n".repeat(30)));
    let pos = wordcraft_doc::Pos {
        story: StoryRef::Body,
        path: session.doc.para_paths(StoryRef::Body)[9].clone(),
        off: 3,
    };
    selection::set_caret(&mut session, &pos, false).unwrap();
    let (shown, first) = update_page_screen(&mut session, 0, 1.5, false, None).unwrap();
    let PageUpdate::Whole(mut page) = first else {
        panic!("nothing was on screen yet");
    };
    let (shown, again) = update_page_screen(&mut session, 0, 1.5, false, Some(&shown)).unwrap();
    assert!(matches!(again, PageUpdate::Same));

    editing::apply(&mut session, Edit::Insert("j".into())).unwrap();
    let (shown, update) = update_page_screen(&mut session, 0, 1.5, false, Some(&shown)).unwrap();
    let PageUpdate::Rows(top, rows) = update else {
        panic!("one line changed");
    };
    assert!(rows.height < page.height / 4);
    let start = top as usize * page.width as usize * 4;
    page.rgba[start..start + rows.rgba.len()].copy_from_slice(&rows.rgba);
    let whole = render_page_screen(&mut session, 0, 1.5, false).unwrap();
    // Rows drawn apart may round one level apart.
    assert!(
        page.rgba
            .iter()
            .zip(&whole.rgba)
            .all(|(a, b)| a.abs_diff(*b) <= 1)
    );

    // Another appearance is another picture of the whole page.
    let (_, dark) = update_page_screen(&mut session, 0, 1.5, true, Some(&shown)).unwrap();
    assert!(matches!(dark, PageUpdate::Whole(_)));
}
