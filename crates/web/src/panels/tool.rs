use decimal::Decimal;
use dioxus::prelude::*;
use editor::{Editor, Group, Trial};
use tools::{Field, Kind, Unit};

use crate::app::use_app;
use crate::controls::{Input, Row, Select, Slider, Switch};

/// All tools, or the one that shows what it would do.
#[component]
pub fn Tools() -> Element {
    let app = use_app();
    let editor = app.editor.read();
    match editor.part().and_then(|part| part.trial()) {
        Some(trial) => rsx! { Trying { trial: Shown(trial.clone()) } },
        None => rsx! {
            for command in editor::commands().filter(|command| command.group == Group::Tool) {
                Row {
                    key: "{command.id}",
                    icon: command.id,
                    text: command.title,
                    hint: command.formerly.join(", "),
                    onclick: move |()| app.run(command.id),
                }
            }
        },
    }
}

/// A tool that is tried, for a component.
#[derive(Clone)]
struct Shown(Trial);

impl PartialEq for Shown {
    fn eq(&self, _: &Self) -> bool {
        false
    }
}

#[component]
fn Trying(trial: Shown) -> Element {
    let mut app = use_app();
    let Trial { tool, setup, .. } = trial.0;
    let editor = app.editor.read();
    let answer = editor.part().and_then(|part| part.answer());
    let counts = answer.map(|answer| {
        let some = answer.output.counts.iter().filter(|count| count.number > 0);
        some.map(ToString::to_string).collect::<Vec<_>>().join(", ")
    });
    let (sentence, button, is_ready) = match (&counts, answer) {
        (Some(counts), Some(answer)) if !answer.output.edit.is_empty() => {
            let lines = answer.changed.len();
            (format!("{counts}."), format!("Change {lines} line{}", if lines == 1 { "" } else { "s" }), true)
        }
        (Some(_), _) => ("Nothing here to change.".into(), "Nothing to do".into(), false),
        (None, _) => (String::from("…"), "Working".into(), false),
    };
    let apply = move |_| {
        if app.change(Editor::apply_tool).is_some() {
            app.say_done(tool.title);
        }
    };
    rsx! {
        Row { icon: "back", text: "All tools", onclick: move |()| app.editor.with_mut(Editor::drop_tool) }
        h3 { class: "title", "{tool.title}" }
        for field in tool.fields {
            Setting {
                key: "{field.id}",
                field: *field,
                value: setup.get(field.id).cloned().unwrap_or_default(),
                onchange: move |value: String| {
                    app.change(|editor| editor.set(field.id, value));
                },
            }
        }
        div { class: "field",
            p { class: "result", "{sentence}" }
            button { class: "apply", disabled: !is_ready, onclick: apply, span { "{button}" } }
        }
    }
}

/// A setting of a tool, or anything else that has a name and a kind.
#[component]
pub fn Setting(field: Field, value: String, onchange: EventHandler<String>) -> Element {
    let set = move |value: String| onchange.call(value);
    match field.kind {
        Kind::Switch => rsx! {
            Switch { label: field.label, on: value == "true", onchange: move |on: bool| set(on.to_string()) }
        },
        Kind::Choice(choices) => rsx! {
            Select {
                label: field.label,
                // A value of somebody's own stays among them.
                options: choices
                    .iter()
                    .map(|choice| [choice.id.to_owned(), choice.label.to_owned()])
                    .chain((!choices.iter().any(|choice| choice.id == value)).then(|| [value.clone(), value.clone()]))
                    .collect::<Vec<_>>(),
                value,
                onchange: set,
            }
        },
        Kind::Number { least, most, unit: Unit::Angle } => rsx! {
            Slider {
                label: field.label,
                value: value.parse::<Decimal>().map_or(0.0, Decimal::to_f64),
                least: least.to_f64(),
                most: most.to_f64(),
                step: 0.1,
                unit: "°",
                onchange: move |value: f64| set(Decimal::from_f64(value).round_places(3).to_string()),
            }
        },
        Kind::Number { .. } | Kind::Text => rsx! {
            div { class: "field",
                label { "{field.label}" }
                Input { label: field.label, value, onchange: set }
            }
        },
    }
}
