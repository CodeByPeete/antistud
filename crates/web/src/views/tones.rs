use dioxus::prelude::*;
use editor::{TextTheme, Theme, Tone};
use ldraw::Colour;

use super::canvas::theme_in_use;
use crate::app::use_app;
use crate::controls::Row;
use crate::device;
use crate::panels::UNKNOWN;

/// The colours of the views and of the text, for the bright or the dark page that is there now. They are kept, and no file changes.
#[component]
pub fn TonesMenu() -> Element {
    let mut app = use_app();
    let viewing = app.viewing.read();
    let which = theme_in_use(app);
    let main = app.editor.read().palette().seen(viewing.main, viewing.main).unwrap_or(UNKNOWN);
    rsx! {
        ColourInput {
            label: "Main colour of the part",
            value: main,
            onchange: move |value| app.viewing.write().main = Colour::Direct(value),
        }
        for (title, tones) in Theme::TONES {
            h3 { key: "{title}", "{title}" }
            for (label, tone) in tones.iter().copied() {
                ColourInput {
                    key: "{label}",
                    label,
                    value: bytes(*tone(&mut viewing.themes[which].clone())),
                    onchange: move |value| {
                        app.viewing.with_mut(|viewing| *tone(&mut viewing.themes[which]) = tone_of(value));
                    },
                }
            }
        }
        h3 { "Text" }
        for (label, name, ink) in TextTheme::INKS {
            ColourInput {
                key: "{label}",
                label,
                value: ink(&mut viewing.themes[which].text.clone()).map_or_else(|| usual(name), bytes),
                onchange: move |value| {
                    app.viewing.with_mut(|viewing| *ink(&mut viewing.themes[which].text) = Some(tone_of(value)));
                },
            }
        }
        hr {}
        Row {
            icon: "undo",
            text: "Usual colours",
            onclick: move |()| app.viewing.with_mut(|viewing| {
                let usual = editor::Viewing::default();
                (viewing.main, viewing.themes[which]) = (usual.main, usual.themes[which]);
            }),
        }
    }
}

fn tone_of(bytes: [u8; 3]) -> Tone {
    bytes.map(|part| f32::from(part) / 255.0)
}

/// A colour of the text as the page has it.
fn usual(name: &str) -> [u8; 3] {
    device::seen_colour(&format!("usual-{name}")).try_into().unwrap_or_default()
}

fn bytes(tone: Tone) -> [u8; 3] {
    tone.map(|part| (part * 255.0).round() as u8)
}

/// A colour that the browser lets somebody choose.
#[component]
fn ColourInput(label: String, value: [u8; 3], onchange: EventHandler<[u8; 3]>) -> Element {
    let [red, green, blue] = value;
    let hex = format!("#{red:02x}{green:02x}{blue:02x}");
    rsx! {
        label { class: "row colour",
            span { "{label}" }
            small { "{hex}" }
            input {
                r#type: "color",
                aria_label: label.clone(),
                value: hex.clone(),
                oninput: move |event| {
                    let digits = u32::from_str_radix(event.value().trim_start_matches('#'), 16);
                    if let Ok([0, value @ ..]) = digits.map(u32::to_be_bytes) {
                        onchange.call(value);
                    }
                },
            }
        }
    }
}

/// The colours of the views for the styles of what lies over them, on a bright and on a dark page.
pub fn style([light, dark]: &[Theme; 2]) -> String {
    let pair = |name: &str, tone: fn(&Theme) -> Tone| {
        let [light, dark] = [light, dark].map(|theme| {
            let [red, green, blue] = bytes(tone(theme));
            format!("rgb({red} {green} {blue})")
        });
        format!("--{name}: light-dark({light}, {dark});")
    };
    [
        pair("view", |theme| theme.background),
        pair("view-ink", |theme| theme.ink),
        pair("hold", |theme| theme.held),
        pair("view-words", |theme| theme.words),
        pair("told", |theme| theme.told()[0]),
        pair("told-pale", |theme| theme.told()[1]),
        pair("band", |theme| theme.band),
        pair("grip", |theme| theme.grip),
        pair("hx", |theme| theme.handles[0]),
        pair("hy", |theme| theme.handles[1]),
        pair("hz", |theme| theme.handles[2]),
        pair("ax", |theme| theme.axes[0]),
        pair("ay", |theme| theme.axes[1]),
        pair("az", |theme| theme.axes[2]),
    ]
    .concat()
}

/// The colours of the text for its styles: those that somebody chose, and the usual ones of the page for the rest.
pub fn text_style(themes: &[Theme; 2]) -> String {
    let inks = TextTheme::INKS.map(|(_, name, ink)| {
        let [light, dark] = themes.map(|mut theme| {
            let chosen = ink(&mut theme.text).map(bytes);
            chosen.map_or_else(
                || format!("var(--usual-{name})"),
                |[red, green, blue]| format!("rgb({red} {green} {blue})"),
            )
        });
        format!("--{name}: light-dark({light}, {dark});")
    });
    inks.concat()
}
