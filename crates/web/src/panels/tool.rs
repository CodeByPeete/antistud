use dioxus::prelude::*;
use editor::{Editor, Trial};
use tools::{Section, TOOLS, Tool};

use crate::app::use_app;
use crate::controls::{IconButton, Row};

mod fields;

use fields::Fields;
pub use fields::{ColourMenu, OffersMenu};

/// All tools, or the one that shows what it would do.
#[component]
pub fn Tools() -> Element {
    let app = use_app();
    // Not a new list whenever a line changes.
    let tried = use_memo(move || app.editor.read().part().and_then(|part| part.trial()).map(|trial| trial.tool.id));
    match tried().and_then(Tool::named) {
        Some(tool) => rsx! { Trying { key: "{tool.id}", tool: tool.id } },
        None => rsx! {
            for section in Section::ALL {
                h3 { "{section.title()}" }
                for tool in TOOLS.iter().filter(|tool| tool.section == section) {
                    Row {
                        key: "{tool.id}",
                        icon: tool.id,
                        text: tool.title,
                        hint: tool.formerly.join(", "),
                        onclick: move |()| app.run(tool.id),
                    }
                }
            }
        },
    }
}

/// A tool that is tried: its settings, what it would do, and the button that does it.
#[component]
fn Trying(tool: &'static str) -> Element {
    let mut app = use_app();
    let editor = app.editor.read();
    let Some((part, Trial { tool, setup, .. })) = editor.part().and_then(|part| Some((part, part.trial()?))) else {
        return rsx! {};
    };
    // While something new is calculated, the last sentence stays.
    let mut told = use_signal(Default::default);
    use_effect(move || {
        if let Some(now) = app.editor.read().part().and_then(|part| part.told())
            && now != *told.peek()
        {
            told.set(now);
        }
    });
    let is_known = part.told().is_some();
    let told = told.read();
    let title = tool.title;
    let apply = move |event: FormEvent| {
        event.prevent_default();
        if app.change(Editor::apply_tool).is_some() {
            app.say_done(title);
        }
    };
    rsx! {
        Row { icon: "back", text: "All tools", onclick: move |()| app.editor.with_mut(Editor::drop_tool) }
        // Enter in a field applies the tool.
        form { onsubmit: apply,
            h3 { class: "title", "{title}" }
            Fields { tool: tool.id, setup: setup.clone() }
            div { class: "field",
                p { class: "result", role: "status", "{told.sentence}" }
                if let Some(text) = &told.text {
                    div { class: "taken",
                        code { "{text}" }
                        IconButton {
                            icon: "duplicate",
                            label: "Copy",
                            onclick: {
                                let text = text.clone();
                                move |()| copy(app, text.clone())
                            },
                        }
                    }
                }
                button { class: "apply", r#type: "submit", disabled: !(is_known && told.is_ready),
                    span { key: "{told.button}", "{told.button}" }
                    if !is_known {
                        Progress {}
                    }
                }
            }
        }
    }
}

/// How far the work is.
#[component]
fn Progress() -> Element {
    let done = 100.0 * *use_app().progress.read();
    rsx! {
        i { class: "busy", role: "progressbar", aria_label: "Working", aria_valuenow: "{done:.0}",
            i { style: "width: {done}%" }
        }
    }
}

/// Puts a text on the clipboard of the system.
fn copy(app: crate::app::App, text: String) {
    wasm_bindgen_futures::spawn_local(async move {
        let clipboard = web_sys::window().map(|window| window.navigator().clipboard());
        let copied = match clipboard {
            Some(clipboard) => wasm_bindgen_futures::JsFuture::from(clipboard.write_text(&text)).await.is_ok(),
            None => false,
        };
        app.say(if copied { "Copied" } else { "This browser doesn't allow copying" });
    });
}
