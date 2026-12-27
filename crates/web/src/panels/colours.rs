use dioxus::prelude::*;
use editor::read_colour;
use ldraw::{Colour, Finish, Paint, Rgb};

use crate::app::{App, use_app};
use crate::controls::Row;

/// The CSS for a colour, over a pattern if one can see through it.
pub fn background([red, green, blue]: Rgb, opacity: u8) -> String {
    format!("--swatch: rgb({red} {green} {blue} / {:.2})", f64::from(opacity) / 255.0)
}

fn name(app: App, colour: Colour) -> String {
    let editor = app.editor.read();
    let known = editor.palette().iter().find(|(code, _)| Colour::Code(*code) == colour);
    known.map_or_else(|| colour.to_string(), |(code, paint)| format!("{}, {code}", paint.name))
}

/// The own colours and those of the library. One press colours what is selected, or shows the part in that colour.
#[component]
pub fn Colours() -> Element {
    let mut app = use_app();
    // Which place of the own colours gets the next colour that is pressed.
    let mut changed = use_signal(|| None::<usize>);
    let editor = app.editor.read();
    let main = app.viewing.read().display.main;
    let own = app.settings.read().palette.0.clone();
    let is_held = editor.part().is_some_and(|part| !part.selection().lines.is_empty());
    let mut groups: [(&str, Vec<(u32, &Paint)>); 4] =
        [("Solid", vec![]), ("Transparent", vec![]), ("Metal", vec![]), ("Special", vec![])];
    for (code, paint) in editor.palette().iter() {
        if matches!(Colour::Code(code), Colour::MAIN | Colour::EDGE) {
            continue;
        }
        let at = match paint.finish {
            Finish::Chrome | Finish::Metal | Finish::MatteMetallic | Finish::Pearlescent => 2,
            Finish::Glitter(_) | Finish::Speckle(_) | Finish::Rubber => 3,
            Finish::Plastic if paint.opacity < 255 => 1,
            Finish::Plastic => 0,
        };
        groups[at].1.push((code, paint));
    }
    let mut take = move |colour: Colour| match changed.take() {
        Some(at) => {
            if let Some(place) = app.settings.write().palette.0.get_mut(at) {
                *place = colour;
            }
        }
        None => app.take_colour(colour),
    };
    let mixed = move |event: FormEvent| {
        if let Some(colour) = read_colour(&event.value()) {
            take(colour);
        }
    };
    let note = if changed().is_some() {
        "Press the colour that goes there".to_owned()
    } else if is_held {
        "Colours the selection".to_owned()
    } else {
        format!("Shows the main colour as {}", name(app, main))
    };
    rsx! {
        p { class: "note", role: "status", "{note}" }
        h3 { "Yours" }
        div { class: "swatches",
            for (at , colour) in own.into_iter().enumerate() {
                button {
                    key: "{at}",
                    class: if changed() == Some(at) { "on" },
                    style: background(surface(app, colour), 255),
                    title: "{name(app, colour)}. Ctrl and a press puts another colour here",
                    aria_label: name(app, colour),
                    onclick: move |event| {
                        let held = event.modifiers();
                        if held.ctrl() || held.meta() { changed.set(Some(at)) } else { take(colour) }
                    },
                }
            }
        }
        for (title , paints) in groups.into_iter().filter(|(_, paints)| !paints.is_empty()) {
            h3 { key: "{title}", "{title}" }
            div { class: "swatches",
                for (code , paint) in paints {
                    button {
                        key: "{code}",
                        class: if main == Colour::Code(code) && !is_held { "on" },
                        style: background(paint.surface, paint.opacity),
                        title: "{paint.name}, {code}",
                        aria_label: "{paint.name}, {code}",
                        onclick: move |_| take(Colour::Code(code)),
                    }
                }
            }
        }
        if is_held {
            h3 { "Follow the part" }
            Row { text: "Main colour", note: "16", onclick: move |()| take(Colour::MAIN) }
            Row { text: "Edge colour", note: "24", onclick: move |()| take(Colour::EDGE) }
        }
        h3 { "More" }
        label { class: "row",
            crate::controls::Icon { name: "colour" }
            span { "Mix your own" }
            input { r#type: "color", aria_label: "Mix your own", onchange: mixed }
        }
        Row { icon: "search", text: "All colours by name", onclick: move |()| app.run("colour-table") }
    }
}

fn surface(app: App, colour: Colour) -> Rgb {
    let editor = app.editor.read();
    let surface = editor.palette().surface(colour);
    surface.map_or([128; 3], |[red, green, blue, _]| [red, green, blue])
}
