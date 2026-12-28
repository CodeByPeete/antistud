use dioxus::prelude::*;
use editor::read_colour;
use ldraw::{Colour, Finish, Paint, Palette, Rgb};

use crate::app::{use_app, use_viewing};
use crate::controls::{Icon, Row};

/// The CSS for a colour, over a pattern if one can see through it.
pub fn background([red, green, blue]: Rgb, opacity: u8) -> String {
    format!("--swatch: rgb({red} {green} {blue} / {:.2})", f64::from(opacity) / 255.0)
}

/// The own colours and those of the library. One press colours what is selected, or shows the part in that colour.
#[component]
pub fn Colours() -> Element {
    let app = use_app();
    let main = use_viewing(|viewing| viewing.main);
    let is_held = use_memo(move || app.editor.read().part().is_some_and(|part| !part.selection().lines.is_empty()));
    let note = if is_held() {
        "Colours the selection".to_owned()
    } else {
        format!("Shows the main colour as {}", title(app.editor.read().palette(), main()))
    };
    rsx! {
        Swatches {
            note,
            chosen: (!is_held()).then_some(main()),
            follows: is_held(),
            onchoose: move |colour| app.take_colour(colour),
        }
        Row { icon: "search", text: "All colours by name", onclick: move |()| app.run("colour-table") }
    }
}

/// All colours that there are, and any other. The own ones can be changed here.
#[component]
pub fn Swatches(
    /// What one press does.
    #[props(default)]
    note: String,
    chosen: Option<Colour>,
    /// Whether the main colour and the edge colour can be chosen too.
    follows: bool,
    onchoose: EventHandler<Colour>,
) -> Element {
    let mut app = use_app();
    // Which place of the own colours gets the next colour that is pressed.
    let mut changed = use_signal(|| None::<usize>);
    let editor = app.editor.read();
    let palette = editor.palette();
    let own = app.settings.read().palette.0.clone();
    let mut groups: [(&str, Vec<(u32, &Paint)>); 4] =
        [("Solid", vec![]), ("Transparent", vec![]), ("Metal", vec![]), ("Special", vec![])];
    for (code, paint) in palette.iter() {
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
        None => onchoose.call(colour),
    };
    let mixed = move |event: FormEvent| {
        if let Some(colour) = read_colour(&event.value()) {
            take(colour);
        }
    };
    let note = if changed().is_some() { "Press the colour that goes there".to_owned() } else { note };
    rsx! {
        p { class: "note", role: "status", "{note}" }
        h3 { "Yours" }
        div { class: "swatches",
            for (at , colour) in own.into_iter().enumerate() {
                button {
                    key: "{at}",
                    r#type: "button",
                    class: if changed() == Some(at) { "on" },
                    style: background(described(palette, colour, colour).1, 255),
                    title: "{title(palette, colour)}. Ctrl and a press puts another colour here",
                    aria_label: title(palette, colour),
                    onclick: move |event| {
                        let held = event.modifiers();
                        if held.ctrl() || held.meta() { changed.set(Some(at)) } else { take(colour) }
                    },
                }
            }
        }
        for (name , paints) in groups.into_iter().filter(|(_, paints)| !paints.is_empty()) {
            h3 { key: "{name}", "{name}" }
            div { class: "swatches",
                for (code , paint) in paints {
                    button {
                        key: "{code}",
                        r#type: "button",
                        class: if chosen == Some(Colour::Code(code)) { "on" },
                        style: background(paint.surface, paint.opacity),
                        title: title(palette, Colour::Code(code)),
                        aria_label: title(palette, Colour::Code(code)),
                        onclick: move |_| take(Colour::Code(code)),
                    }
                }
            }
        }
        if follows {
            h3 { "Follow the part" }
            for (colour , code) in [(Colour::MAIN, "16"), (Colour::EDGE, "24")] {
                Row {
                    key: "{code}",
                    text: described(palette, colour, colour).0,
                    note: code,
                    on: chosen == Some(colour),
                    onclick: move |()| take(colour),
                }
            }
        }
        h3 { "More" }
        label { class: "row",
            Icon { name: "colour" }
            span { "Mix your own" }
            input { r#type: "color", aria_label: "Mix your own", onchange: mixed }
        }
    }
}

/// The name of a colour and how it looks where the main colour is `main`.
pub fn described(palette: &Palette, main: Colour, colour: Colour) -> (String, Rgb) {
    let name = match colour {
        Colour::MAIN => "Main colour".to_owned(),
        Colour::EDGE => "Edge colour".to_owned(),
        Colour::Code(code) => palette.get(code).map_or_else(|| format!("Colour {code}"), |paint| paint.name.clone()),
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

/// The name of a colour with its number, if it has one.
fn title(palette: &Palette, colour: Colour) -> String {
    let (name, _) = described(palette, colour, colour);
    if let Colour::Code(code) = colour { format!("{name}, {code}") } else { name }
}
