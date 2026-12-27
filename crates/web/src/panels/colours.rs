use dioxus::prelude::*;
use ldraw::{Colour, Palette, Rgb};
use tools::Tool;

use crate::app::{use_app, use_viewing};
use crate::controls::Row;

/// The colours of the library. One press gives the selection that colour, or shows the part in it if nothing is
/// selected.
#[component]
pub fn Colours() -> Element {
    let mut app = use_app();
    let main = use_viewing(|viewing| viewing.main);
    let selects = use_memo(move || app.editor.read().part().is_some_and(|part| !part.selection().lines.is_empty()));
    let choose = move |colour: Colour| {
        if !selects() {
            app.viewing.with_mut(|viewing| viewing.main = colour);
        } else if let Some(tool) = Tool::named("colour") {
            app.change(|editor| editor.apply_now(tool, [("colour".to_owned(), colour.to_string())].into()));
        }
    };
    let (name, _) = described(app.editor.read().palette(), main(), main());
    rsx! {
        p { class: "note",
            if selects() { "Colours the selection" } else { "Shows the part in {name}" }
        }
        Swatches { chosen: (!selects()).then_some(main()), follows: selects(), onchoose: choose }
    }
}

/// All colours of the library.
#[component]
pub fn Swatches(
    chosen: Option<Colour>,
    /// Whether the main colour and the edge colour can be chosen too.
    #[props(default = true)]
    follows: bool,
    onchoose: EventHandler<Colour>,
) -> Element {
    let app = use_app();
    let main = use_viewing(|viewing| viewing.main);
    let editor = app.editor.read();
    let palette = editor.palette();
    let paints = palette.iter().filter(|(code, _)| !matches!(Colour::Code(*code), Colour::MAIN | Colour::EDGE));
    let (solid, clear): (Vec<_>, Vec<_>) = paints.partition(|(_, paint)| paint.opacity == 255);
    rsx! {
        if follows {
            for (colour, code) in [(Colour::MAIN, "16"), (Colour::EDGE, "24")] {
                Row {
                    key: "{code}",
                    text: described(palette, main(), colour).0,
                    note: code,
                    on: chosen == Some(colour),
                    onclick: move |()| onchoose.call(colour),
                }
            }
        }
        for (title, paints) in [("Solid", solid), ("Transparent", clear)] {
            h3 { "{title}" }
            div { class: "swatches",
                for (code, paint) in paints {
                    button {
                        key: "{code}",
                        r#type: "button",
                        class: if chosen == Some(Colour::Code(code)) { "on" },
                        style: "background: rgb({paint.surface[0]} {paint.surface[1]} {paint.surface[2]})",
                        title: "{paint.name.replace('_', \" \")}, {code}",
                        aria_label: "{paint.name.replace('_', \" \")}",
                        onclick: move |_| onchoose.call(Colour::Code(code)),
                    }
                }
            }
        }
    }
}

/// The name of a colour and how it looks where the main colour is `main`.
pub fn described(palette: &Palette, main: Colour, colour: Colour) -> (String, Rgb) {
    let name = match colour {
        Colour::MAIN => "Main colour".to_owned(),
        Colour::EDGE => "Edge colour".to_owned(),
        Colour::Code(code) => {
            palette.get(code).map_or_else(|| format!("Colour {code}"), |paint| paint.name.replace('_', " "))
        }
        other => other.to_string(),
    };
    let shown = match colour {
        Colour::MAIN => palette.surface(main),
        Colour::EDGE => palette.get(16).map(|paint| [paint.edge[0], paint.edge[1], paint.edge[2], 255]),
        other => palette.surface(other),
    };
    let [red, green, blue, _] = shown.unwrap_or([128; 4]);
    (name, [red, green, blue])
}
