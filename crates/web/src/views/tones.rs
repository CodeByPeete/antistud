use dioxus::prelude::*;
use editor::{Theme, Tone};
use ldraw::Colour;

use super::canvas::theme_in_use;
use crate::app::use_app;
use crate::controls::Row;
use crate::panels::UNKNOWN;

/// The colours of the views, for the bright or the dark page that is there now. They are kept, and no file changes.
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
            onchange: move |value: [u8; 3]| {
                app.viewing.with_mut(|viewing| viewing.main = Colour::Direct(value));
            },
        }
        hr {}
        for (label, tone) in Theme::TONES {
            ColourInput {
                key: "{label}",
                label,
                value: bytes(*tone(&mut viewing.themes[which].clone())),
                onchange: move |value: [u8; 3]| app.viewing.with_mut(|viewing| {
                    *tone(&mut viewing.themes[which]) = value.map(|part| f32::from(part) / 255.0);
                }),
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
        pair("ax", |theme| theme.axes[0]),
        pair("ay", |theme| theme.axes[1]),
        pair("az", |theme| theme.axes[2]),
    ]
    .concat()
}
