use dioxus::prelude::*;
use ldraw::Colour;

use crate::app::use_app;

/// The colours of the library. One press shows the part in that colour.
#[component]
pub fn Colours() -> Element {
    let mut app = use_app();
    let editor = app.editor.read();
    let main = app.viewing.read().display.main;
    let (solid, clear): (Vec<_>, Vec<_>) = editor
        .palette()
        .iter()
        .filter(|(code, _)| !matches!(Colour::Code(*code), Colour::MAIN | Colour::EDGE))
        .partition(|(_, paint)| paint.opacity == 255);
    rsx! {
        for (title, paints) in [("Solid", solid), ("Transparent", clear)] {
            h3 { "{title}" }
            div { class: "swatches",
                for (code, paint) in paints {
                    button {
                        key: "{code}",
                        class: if main == Colour::Code(code) { "on" },
                        style: "background: rgb({paint.surface[0]} {paint.surface[1]} {paint.surface[2]})",
                        title: "{paint.name.replace('_', \" \")}, {code}",
                        aria_label: "{paint.name.replace('_', \" \")}",
                        onclick: move |_| app.viewing.with_mut(|viewing| viewing.display.main = Colour::Code(code)),
                    }
                }
            }
        }
    }
}
