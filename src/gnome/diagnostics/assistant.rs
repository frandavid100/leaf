//! The assistant from end to end, with a service simulated in this process.
use super::*;
use posy_ui::conversation::posy_ai::{Account, Service};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use wordcraft_doc::StoryRef;
use wordcraft_gnome::{review as revisions, selection};

async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        glib::timeout_future(std::time::Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {what}");
}
/// Time to take a picture of it, when somebody asks for pictures.
async fn show(name: &str) {
    glib::timeout_future(std::time::Duration::from_millis(300)).await;
    eprintln!("ASSISTANT_READY {name}");
    if std::env::var_os("LEAF_ASSISTANT_PICTURES").is_some() {
        glib::timeout_future(std::time::Duration::from_millis(2500)).await;
    }
}

/// Gives each answer in turn: what it says and the changes it asks for.
fn serve(answers: Vec<(&'static str, Value)>) -> (String, std::sync::mpsc::Receiver<String>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    let (tell, asked) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for (text, changes) in answers {
            let (mut stream, _) = listener.accept().unwrap();
            let mut from = BufReader::new(stream.try_clone().unwrap());
            let mut size = 0;
            loop {
                let mut line = String::new();
                from.read_line(&mut line).unwrap();
                if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                    size = value.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; size];
            from.read_exact(&mut body).unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap();
            let last = body["messages"].as_array().unwrap().last().unwrap();
            let _ = tell.send(last["content"].as_str().unwrap_or_default().to_string());
            let chunk = |delta: Value, stop: Value| {
                let choice = json!({"index": 0, "delta": delta, "finish_reason": stop});
                format!("data: {}\n\n", json!({ "choices": [choice] }))
            };
            let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close";
            write!(
                stream,
                "{head}\r\n\r\n{}",
                chunk(json!({"content": text}), Value::Null)
            )
            .unwrap();
            let stop = if changes.is_null() {
                "stop"
            } else {
                let input = json!({ "changes": changes }).to_string();
                let function = json!({"name": "propose_changes", "arguments": input});
                let call = json!({"index": 0, "id": "1", "type": "function", "function": function});
                let delta = json!({ "tool_calls": [call] });
                write!(stream, "{}", chunk(delta, Value::Null)).unwrap();
                "tool_calls"
            };
            write!(stream, "{}data: [DONE]\n\n", chunk(json!({}), stop.into())).unwrap();
        }
    });
    (base, asked)
}

const LINES: [&str; 7] = [
    "Cuidarlo entre todos",
    "El estanque es de quien lo mira y de quien vive en él. El primer sábado de cada mes quedamos para limpiar la orilla.",
    "Trae guantes y botas. Nosotros ponemos las bolsas, las redes y el desayuno.",
    "Tres cosas que ayudan",
    "No des pan a los patos: les sienta mal y ensucia el agua. Si quieres darles algo, lleva guisantes.",
    "Deja las piedras donde están. Debajo hay más vida de la que parece.",
    "Lleva al perro atado cerca de los juncos, sobre todo en primavera.",
];
fn pond() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::from_text(&LINES.join("\n")));
    for line in [0, 3] {
        selection::set_caret(&mut s, &Pos::body(line, 0), false).unwrap();
        s.run(
            "para.style",
            &json!({"style": if line == 0 { "Heading1" } else { "Heading2" }}),
        )
        .unwrap();
    }
    select(&mut s, 2, "guantes y botas");
    s.run("format.bold", &json!({})).unwrap();
    wordcraft_gnome::proofing::language(&mut s, "es-ES", false, true).unwrap();
    select(&mut s, 2, "guantes y botas");
    let me = wordcraft_gnome::preferences::user_name();
    s.author = "Marta Soler".into();
    wordcraft_gnome::annotations::add_comment(&mut s, "¿Quién pone las botas de los niños?")
        .unwrap();
    let id = wordcraft_gnome::annotations::comments(&s)[0].id;
    for (author, text) in [
        (me.as_str(), "Las pone el centro. Lo añado."),
        ("Jordi Pla", "Hay 15 pares, del 28 al 36."),
    ] {
        s.author = author.into();
        wordcraft_gnome::annotations::reply(&mut s, id, text).unwrap();
    }
    s.author = me;
    selection::set_caret(&mut s, &Pos::body(0, 0), false).unwrap();
    s
}
/// The sidebar's own bar is in sight.
fn button_bar(window: &ApplicationWindow) -> bool {
    find_widget(window.upcast_ref::<gtk::Widget>(), "sidebar-primary-header")
        .unwrap()
        .is_mapped()
}
fn select(s: &mut Session, line: usize, words: &str) {
    let text = s.doc.para_at(&Pos::body(line, 0)).unwrap().text.clone();
    let at = text.find(words).unwrap();
    selection::select_range(s, &Pos::body(line, at), &Pos::body(line, at + words.len())).unwrap();
}

pub(in crate::gnome) fn run(ui: &Rc<Ui>, window: &ApplicationWindow, _app: &Application) {
    let (ui, window) = (ui.clone(), window.clone());
    glib::spawn_future_local(async move {
        opened(&ui, pond(), "El estanque del parque.docx");
        window.present();
        let review = ui.review.borrow().as_ref().unwrap().clone();
        review.show(None);
        let list = ui.navigation_pages.clone();
        // Without a service there is nothing of it.
        assert!(ui.assistant.borrow().is_none());
        assert!(list.child_by_name("assistant").is_none());
        show("off").await;

        let new =
            "El primer sábado de cada mes, a las diez, limpiamos juntos la orilla. ¿Te apuntas?";
        let old = "El primer sábado de cada mes quedamos para limpiar la orilla.";
        let (base, asked) = serve(vec![
            (
                "He añadido la hora y una pregunta al final, para que suene a invitación.",
                json!([{"paragraph": 1, "action": "replace", "text": LINES[1].replace(old, new)}]),
            ),
            (
                "Está casi lista. Le añadiría un juego para los más pequeños y cuánto dura la visita.",
                Value::Null,
            ),
        ]);
        assistant::set_account(Some(Account::new(Service::Ollama).base(&base).model("m")));
        let button = |name: &str| {
            find_widget(window.upcast_ref::<gtk::Widget>(), name)
                .and_downcast::<gtk::Button>()
                .unwrap()
        };
        let bar = || button_bar(&window);
        assert!(button("review-ask").is_mapped() && button("review-comment").is_mapped());
        show("buttons").await;
        {
            let mut current = ui.current.borrow_mut();
            select(&mut current.as_mut().unwrap().session, 1, old);
        }
        refresh_selection(&ui);
        // A comment and a question begin the same way, each with its page.
        button("review-comment").emit_clicked();
        until("the new comment", || {
            list.visible_child_name().as_deref() == Some("comment")
        })
        .await;
        assert!(!button("review-ask").is_mapped() && !bar());
        show("new-comment").await;
        ui.review.borrow().as_ref().unwrap().show(None);
        until("the list", || button("review-ask").is_mapped() && bar()).await;
        button("review-ask").emit_clicked();
        let field = find_widget(&list, "assistant-start").unwrap();
        until("the page", || field.is_mapped() && !bar()).await;
        show("new-question").await;
        let write = |root: &gtk::Widget, said: &str| {
            fn view(w: &gtk::Widget) -> Option<gtk::TextView> {
                w.downcast_ref().cloned().or_else(|| {
                    std::iter::successors(w.first_child(), |c| c.next_sibling())
                        .find_map(|c| view(&c))
                })
            }
            fn send(w: &gtk::Widget) -> Option<gtk::Button> {
                w.downcast_ref::<gtk::Button>()
                    .filter(|b| b.has_css_class("circular"))
                    .cloned()
                    .or_else(|| {
                        std::iter::successors(w.first_child(), |c| c.next_sibling())
                            .find_map(|c| send(&c))
                    })
            }
            view(root).unwrap().buffer().set_text(said);
            send(root).unwrap().emit_clicked();
        };
        let changes = || {
            let mut current = ui.current.borrow_mut();
            revisions::changes(&mut current.as_mut().unwrap().session).unwrap()
        };
        let text = || {
            let current = ui.current.borrow();
            let doc = &current.as_ref().unwrap().session.doc;
            doc.final_text(StoryRef::Body)
        };
        write(&field, "Hazlo más cercano y di que es a las diez");
        assert_eq!(list.visible_child_name().as_deref(), Some("assistant"));
        assert!(!field.is_mapped());
        until("the change", || !changes().is_empty()).await;
        let sent = asked.recv().unwrap();
        assert!(sent.contains(old) && sent.contains("[1] El estanque"));
        assert!(
            !sent.contains(LINES[2]),
            "only what the question is about leaves"
        );
        assert!(
            text().contains(new) && changes()[0].author == "Asistente"
                || changes()[0].author == "Assistant"
        );
        show("talk").await;

        let click = |label: &[&str]| {
            fn find(w: &gtk::Widget, label: &[&str]) -> Option<gtk::Button> {
                let here = w.is_mapped()
                    && w.is::<gtk::Button>()
                    && w.first_child()
                        .and_downcast::<gtk::Label>()
                        .is_some_and(|l| label.contains(&l.label().as_str()));
                if here {
                    return w.downcast_ref().cloned();
                }
                std::iter::successors(w.first_child(), |c| c.next_sibling())
                    .find_map(|c| find(&c, label))
            }
            find(list.upcast_ref(), label)
                .map(|b| b.emit_clicked())
                .is_some()
        };
        assert!(click(&["Aceptar", "Accept"]));
        assert!(changes().is_empty() && text().contains(new));
        show("accepted").await;
        // Undoing it brings the question back, and rejecting it in Review answers it too.
        let undo = || {
            let mut current = ui.current.borrow_mut();
            current
                .as_mut()
                .unwrap()
                .session
                .run("edit.undo", &json!({}))
                .unwrap();
        };
        undo();
        after_history_change(&ui);
        assert_eq!(changes().is_empty(), false);
        until("the question again", || {
            fn any(w: &gtk::Widget) -> bool {
                w.is_mapped()
                    && w.downcast_ref::<gtk::Label>()
                        .is_some_and(|l| matches!(l.label().as_str(), "Aceptar" | "Accept"))
                    || std::iter::successors(w.first_child(), |c| c.next_sibling()).any(|c| any(&c))
            }
            any(list.upcast_ref())
        })
        .await;
        find_widget(&list, "assistant-back")
            .and_downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
        until("the card", || {
            find_widget(&list, "assistant-talk-1").is_some_and(|w| w.is_mapped())
        })
        .await;
        assert!(button("review-ask").is_mapped() && bar());
        show("list").await;
        let card = find_widget(&ui.navigation_pages, "comment-go-0").and_downcast::<gtk::Button>();
        card.unwrap().emit_clicked();
        show("comment").await;
        ui.review.borrow().as_ref().unwrap().show(None);
        // The first words have a change of their own in the list.
        while click(&["Rechazar", "Reject"]) {
            glib::timeout_future(std::time::Duration::from_millis(400)).await;
        }
        assert!(text().contains(old) && !text().contains(new));

        {
            let mut current = ui.current.borrow_mut();
            let s = &mut current.as_mut().unwrap().session;
            selection::set_caret(s, &Pos::body(0, 0), false).unwrap();
        }
        refresh_selection(&ui);
        // Nothing selected: a comment is about its paragraph and a question, about the document.
        compose_comment(&ui);
        until("the paragraph", || {
            fn any(w: &gtk::Widget, text: &str) -> bool {
                w.is_mapped()
                    && w.downcast_ref::<gtk::Label>()
                        .is_some_and(|l| l.text().contains(text))
                    || std::iter::successors(w.first_child(), |c| c.next_sibling())
                        .any(|c| any(&c, text))
            }
            any(list.upcast_ref(), LINES[0])
        })
        .await;
        show("paragraph").await;
        assistant::ask(&ui);
        until("the page", || field.is_mapped()).await;
        show("whole").await;
        write(&field, "¿Qué le falta para llevarla a un colegio?");
        let sent = asked
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert!(LINES.iter().all(|line| sent.contains(line)));
        show("document").await;
        // It comes back with the file, and with the same service.
        let has = |text: &str| {
            fn any(w: &gtk::Widget, text: &str) -> bool {
                w.is_mapped()
                    && w.downcast_ref::<gtk::Label>()
                        .is_some_and(|l| l.text().contains(text))
                    || std::iter::successors(w.first_child(), |c| c.next_sibling())
                        .any(|c| any(&c, text))
            }
            any(list.upcast_ref(), text)
        };
        until("the answer", || has("Está casi lista")).await;
        let file =
            std::env::temp_dir().join(format!("leaf-conversations-{}.docx", std::process::id()));
        files::write_to(&ui, &file).unwrap();
        let session = wordcraft_gnome::open_document(&file).unwrap();
        opened(&ui, session, "El estanque del parque.docx");
        reopen::shows_file(&ui, &file);
        ui.review.borrow().as_ref().unwrap().show(None);
        for talk in ["assistant-talk-1", "assistant-talk-2"] {
            until("the saved conversations", || {
                find_widget(&list, talk).is_some_and(|w| w.is_mapped())
            })
            .await;
        }
        show("reopened").await;
        find_widget(&list, "assistant-talk-1")
            .and_then(|card| card.first_child())
            .and_downcast::<gtk::Button>()
            .unwrap()
            .emit_clicked();
        until("the old talk", || {
            has("He añadido la hora") && (has("Rechazado") || has("Rejected"))
        })
        .await;
        show("recalled").await;
        assistant::set_account(Some(Account::new(Service::Mistral).model("m")));
        assert_eq!(wordcraft_gnome::conversations::load(&file).len(), 0);
        std::fs::remove_file(&file).unwrap();
        assistant::set_account(None);
        assert!(ui.assistant.borrow().is_none());
        assert_eq!(list.visible_child_name().as_deref(), Some("review"));
        until("the list without it", || {
            find_widget(&list, "assistant-talk-1").is_none()
        })
        .await;
        assert!(changes().is_empty());
        show("off-again").await;
        eprintln!("ASSISTANT_UI_OK");
        std::process::exit(0);
    });
}
