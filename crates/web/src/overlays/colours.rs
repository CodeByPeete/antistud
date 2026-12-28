use dioxus::prelude::*;
use ldraw::Colour;

use super::Dialog;
use crate::app::use_app;
use crate::controls::SearchField;

/// All colours by name. One press takes a colour.
#[component]
pub fn ColourTable() -> Element {
    let mut app = use_app();
    let words = use_signal(String::new);
    let editor = app.editor.read();
    let wanted = words.read().to_lowercase();
    let table = editor::colour_table(editor.palette());
    let found = table.into_iter().filter(|(code, paint)| {
        wanted.split_whitespace().all(|word| paint.name.to_lowercase().contains(word) || code.to_string() == word)
    });
    rsx! {
        Dialog { title: "All colours",
            SearchField { hint: "Name or number", words }
            div { class: "list",
                for (code , paint) in found {
                    button {
                        key: "{code}",
                        class: "row",
                        onclick: move |_| {
                            app.overlay.set(None);
                            app.take_colour(Colour::Code(code));
                        },
                        i { class: "sample", style: crate::panels::background(paint.surface, paint.opacity) }
                        span { "{paint.name}" }
                        small { "{code}" }
                    }
                }
            }
        }
    }
}
