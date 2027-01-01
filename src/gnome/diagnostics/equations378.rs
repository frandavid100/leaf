//! The equation window: LaTeX typed by hand, structures, slots, both notations and a later change.
use super::*;
use wordcraft_gnome::equations::{self, Equation};

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        pause(25).await;
    }
    panic!("timed out waiting for {what}");
}
async fn pause(milliseconds: u64) {
    glib::timeout_future(std::time::Duration::from_millis(milliseconds)).await;
}
/// Tell the script to act, and leave it time to photograph.
async fn ready(step: &str) {
    pause(300).await;
    eprintln!("EQUATIONS378_READY {step}");
}
async fn photograph(step: &str) {
    ready(step).await;
    pause(1100).await;
}

struct Window(adw::Dialog);
impl Window {
    async fn open(window: &ApplicationWindow) -> Self {
        until("the equation window", || window.visible_dialog().is_some()).await;
        let dialog = window.visible_dialog().unwrap();
        assert_eq!(dialog.widget_name(), "equation-dialog");
        Self(dialog)
    }
    fn find<T: IsA<gtk::Widget>>(&self, name: &str) -> T {
        find_widget(&self.0, name).and_downcast().expect(name)
    }
    fn buffer(&self) -> gtk::TextBuffer {
        self.find::<gtk::TextView>("equation-input").buffer()
    }
    fn text(&self) -> String {
        let buffer = self.buffer();
        let (start, end) = buffer.bounds();
        buffer.text(&start, &end, false).into()
    }
    fn write(&self, text: &str) {
        self.buffer().set_text(text);
    }
    fn latex(&self) -> bool {
        self.find::<gtk::ToggleButton>("equation-latex").is_active()
    }
    fn can_apply(&self) -> bool {
        self.find::<gtk::Button>("reference-apply").is_sensitive()
    }
    fn message(&self) -> gtk::Label {
        self.find("equation-message")
    }
    fn group(&self, index: usize) -> gtk::MenuButton {
        self.find(&format!("equation-group-{index}"))
    }
    /// The button of a group that says this.
    fn choice(&self, index: usize, name: &str) -> gtk::Button {
        let popover = self.group(index).popover().expect("the menu");
        let mut found = None;
        insert48_checks::find_all(popover.upcast_ref(), &mut |widget| {
            if widget.tooltip_text().as_deref() == Some(name) {
                found = widget.downcast_ref::<gtk::Button>().cloned();
            }
        });
        found.expect(name)
    }
}

fn equation(ui: &Ui) -> Option<Equation> {
    equations::target(&ui.current.borrow().as_ref()?.session)
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        opened(
            &ui,
            Session::new(wordcraft_doc::Document::from_text("")),
            "Equations",
        );
        window.set_title(Some("Leaf Equations378"));
        window.present();
        ui.document_box.grab_focus();
        pause(400).await;

        let started = std::time::Instant::now();
        show_equation(&ui, &window);
        let opening = started.elapsed();
        let first = Window::open(&window).await;
        let started = std::time::Instant::now();
        first.write("\\int_0^\\infty e^{-x^2}dx=\\frac{\\sqrt{\\pi}}{2}");
        let writing = started.elapsed();
        pause(700).await;
        first.0.close();
        eprintln!("EQUATIONS378_TIME open {opening:?}, change {writing:?}");
        until("the window to close", || window.visible_dialog().is_none()).await;
        ui.document_box.grab_focus();
        ready("open").await;
        let editor = Window::open(&window).await;
        assert!(!editor.latex() && !editor.can_apply());
        photograph("empty").await;

        // A backslash is enough to know that it is LaTeX.
        ready("latex").await;
        until("the LaTeX", || editor.text() == "\\frac{a+b}{c}=").await;
        assert!(editor.latex() && editor.can_apply());
        editor.group(3).popup();
        photograph("structures").await;
        editor
            .choice(3, wordcraft_gnome::t!("Summation"))
            .emit_clicked();
        assert_eq!(
            editor.text(),
            "\\frac{a+b}{c}=\\sum_{⬚}^{⬚}{⬚}",
            "it stays in LaTeX"
        );
        assert!(!editor.can_apply());
        assert!(editor.message().has_css_class("dim-label"));
        photograph("slots").await;
        // Typing fills in the first slot, and Tab goes to the next one.
        ready("fill").await;
        until("the slots to be filled in", || {
            editor.text() == "\\frac{a+b}{c}=\\sum_{i=1}^{n}{x_i}"
        })
        .await;
        assert!(editor.can_apply());
        editor.group(10).popup();
        photograph("signs").await;
        editor.group(10).popdown();
        editor
            .find::<gtk::ToggleButton>("equation-unicodemath")
            .set_active(true);
        let unicode = editor.text();
        assert!(!unicode.contains('\\') && editor.can_apply(), "{unicode}");
        photograph("unicodemath").await;
        editor
            .find::<gtk::ToggleButton>("equation-latex")
            .set_active(true);
        assert!(editor.latex() && editor.can_apply());
        ready("insert").await;
        until("the window to close", || window.visible_dialog().is_none()).await;
        let written = equation(&ui).expect("the equation").latex.unwrap();
        assert_eq!(written, "\\frac{a+b}{c}=\\sum_{i=1}^n x_i");
        assert!(wordcraft_gnome::preferences::equations_in_latex());

        // The same window changes it, and a wrong name can't be applied.
        ready("open-again").await;
        let editor = Window::open(&window).await;
        assert_eq!(editor.text(), written);
        editor.write("\\frac{a}{b}+\\foo{x}");
        assert!(!editor.can_apply());
        assert!(editor.message().has_css_class("error"));
        photograph("wrong").await;
        // Signs by their name in UnicodeMath too, as in Word.
        editor.write("");
        editor
            .find::<gtk::ToggleButton>("equation-unicodemath")
            .set_active(true);
        editor.find::<gtk::TextView>("equation-input").grab_focus();
        ready("names").await;
        until("the signs", || editor.text() == "α/β").await;
        assert!(!editor.latex());
        // A power of what is written before it.
        let end = editor.buffer().end_iter();
        editor.buffer().place_cursor(&end);
        editor.group(1).popup();
        pause(200).await;
        editor
            .choice(1, wordcraft_gnome::t!("Power"))
            .emit_clicked();
        assert_eq!(editor.text(), "α/β^(⬚)");
        editor.write(
            "\\begin{pmatrix}\\cos\\theta & -\\sin\\theta \\\\ \\sin\\theta & \\cos\\theta\\end{pmatrix}",
        );
        assert!(editor.latex());
        assert!(editor.can_apply(), "{}", editor.message().text());
        editor
            .find::<gtk::CheckButton>("equation-own-line")
            .set_active(true);
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        photograph("dark").await;
        editor.group(8).popup();
        photograph("dark-structures").await;
        editor.group(8).popdown();
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
        editor.find::<gtk::Button>("reference-apply").emit_clicked();
        until("the window to close", || window.visible_dialog().is_none()).await;
        let changed = equation(&ui).expect("the equation");
        assert!(changed.display && changed.latex.unwrap().contains("pmatrix"));
        photograph("document").await;
        // One Undo for the whole change.
        ready("undo").await;
        until("Undo", || {
            equation(&ui).is_some_and(|e| e.latex.as_ref() == Some(&written))
        })
        .await;
        eprintln!("EQUATIONS378_UI_OK");
        std::process::exit(0);
    });
}
