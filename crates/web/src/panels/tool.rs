use dioxus::prelude::*;
use editor::{Command, Editor, Trial};
use tools::{Section, TOOLS, Tool};

use crate::app::use_app;
use crate::controls::{IconButton, Row};

mod fields;
mod fonts;

use fields::set;
pub use fields::{ColourMenu, Fields, OffersMenu, Setting};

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
                        onclick: move |()| app.run(Command::of_tool(tool)),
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
        let editor = app.editor.read();
        let Some((part, now)) = editor.part().and_then(|part| Some((part, part.told()?))) else { return };
        if now != *told.peek() {
            told.set(now);
            // There is nothing else to look at yet.
            if part.draws_nothing() {
                app.viewing.with_mut(|viewing| viewing.eyes.iter_mut().for_each(|eye| eye.needs_fit = true));
            }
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
            Fields {
                fields: tool.fields,
                setup: setup.clone(),
                onchange: move |(field, value): (&str, String)| set(app, field, value),
            }
            div { class: "field",
                p { class: "result", role: "status", "{told.sentence}" }
                if let Some(text) = &told.text {
                    div { class: "taken",
                        code { translate: "no", "{text}" }
                        IconButton {
                            icon: "duplicate",
                            label: "Copy",
                            onclick: {
                                let text = text.clone();
                                move |()| app.copy(text.clone())
                            },
                        }
                    }
                }
                if let Some(file) = &told.file {
                    div { class: "taken",
                        code { translate: "no", "{file.path}" }
                        small { if file.is_official { "Official size" } else { "Not an official size" } }
                        IconButton {
                            icon: "open",
                            label: "Open as a part of its own",
                            onclick: move |()| {
                                app.change(Editor::open_made);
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
