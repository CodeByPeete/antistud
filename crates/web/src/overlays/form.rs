use dioxus::prelude::*;
use editor::{Done, commands};

use super::Dialog;
use crate::app::{Reply, use_app};
use crate::panels::Fields;

/// Asks for what a command has to know. It stays open until the command can be done with it.
#[component]
pub fn Form(command: &'static str, reply: Reply<Done>) -> Element {
    let mut app = use_app();
    let Some(command) = commands().find(|known| known.id == command) else { return rsx! {} };
    let mut setup = use_signal(|| command.usual_setup(&app.editor.peek(), &app.viewing.peek()));
    let mut problem = use_signal(String::new);
    let run = move |event: FormEvent| {
        event.prevent_default();
        match app.run_with(command.id, &setup.read()) {
            Ok(done) => {
                app.overlay.set(None);
                reply.give(done);
            }
            Err(error) => problem.set(error.to_string()),
        }
    };
    rsx! {
        Dialog { title: command.title,
            form { onsubmit: run,
                Fields {
                    fields: command.fields(),
                    setup: setup.read().clone(),
                    onchange: move |(field, value): (&str, String)| {
                        problem.set(String::new());
                        setup.write().insert(field.to_owned(), value);
                    },
                }
                p { class: "note bad", role: "alert", "{problem}" }
                footer {
                    button { class: "apply", r#type: "submit", "{command.title}" }
                }
            }
        }
    }
}
