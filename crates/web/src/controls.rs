use dioxus::prelude::*;

/// A picture from `icons.svg`, in the colour of the text.
#[component]
pub fn Icon(name: String) -> Element {
    rsx! {
        svg { class: "icon", "aria-hidden": "true",
            r#use { href: "icons.svg#{name}" }
        }
    }
}

/// A button that is only a picture.
#[component]
pub fn IconButton(
    icon: String,
    label: String,
    #[props(default)] keys: String,
    #[props(default)] disabled: bool,
    onclick: EventHandler,
) -> Element {
    let title = if keys.is_empty() { label.clone() } else { format!("{label} ({keys})") };
    rsx! {
        button { class: "icon-button", aria_label: label, title, disabled, onclick: move |_| onclick.call(()),
            Icon { name: icon }
        }
    }
}

/// Choices side by side, one of which is taken.
#[component]
pub fn Tabs(
    label: String,
    names: Vec<String>,
    /// How many things wait there, where it matters.
    #[props(default)]
    counts: Vec<usize>,
    chosen: usize,
    onchoose: EventHandler<usize>,
) -> Element {
    rsx! {
        div { class: "tabs", role: "tablist", aria_label: label,
            for (at, name) in names.into_iter().enumerate() {
                button {
                    role: "tab",
                    class: if at == chosen { "on" },
                    aria_selected: at == chosen,
                    onclick: move |_| onchoose.call(at),
                    "{name}"
                    if let Some(count) = counts.get(at).filter(|count| **count > 0) {
                        sup { "{count}" }
                    }
                }
            }
        }
    }
}

/// A line of a list that can be pressed.
#[component]
pub fn Row(
    #[props(default)] icon: String,
    text: String,
    #[props(default)] note: String,
    #[props(default)] hint: String,
    #[props(default)] on: bool,
    /// The line of a part that somebody takes along who drags it.
    #[props(default)]
    line: Option<String>,
    onclick: EventHandler,
) -> Element {
    let is_draggable = line.is_some();
    let drag = move |event: DragEvent| {
        if let Some(line) = &line {
            // It only fails where nothing can be dragged.
            let _ = event.data_transfer().set_data("text/x-ldraw", line);
        }
    };
    rsx! {
        button {
            class: if on { "row on" } else { "row" },
            title: hint,
            draggable: is_draggable,
            ondragstart: drag,
            onclick: move |_| onclick.call(()),
            if !icon.is_empty() {
                Icon { name: icon }
            }
            span { "{text}" }
            if !note.is_empty() {
                small { "{note}" }
            }
        }
    }
}

/// Yes or no.
#[component]
pub fn Switch(label: String, on: bool, onchange: EventHandler<bool>) -> Element {
    rsx! {
        button { class: "switch", role: "switch", aria_checked: on, onclick: move |_| onchange.call(!on),
            span { "{label}" }
            i {}
        }
    }
}

/// A value between two others, to be dragged.
#[component]
pub fn Slider(
    label: String,
    value: f64,
    least: f64,
    most: f64,
    #[props(default = 1.0)] step: f64,
    #[props(default)] unit: String,
    onchange: EventHandler<f64>,
) -> Element {
    let part = 100.0 * (value - least) / (most - least);
    rsx! {
        div { class: "field",
            label { "{label}" b { "{value}{unit}" } }
            input {
                r#type: "range",
                aria_label: label,
                min: least,
                max: most,
                step,
                value,
                style: "--p: {part}%",
                oninput: move |event| {
                    if let Ok(value) = event.value().parse() {
                        onchange.call(value);
                    }
                },
            }
        }
    }
}

/// A value that is typed. `onchange` is told when it is finished.
#[component]
pub fn Input(
    #[props(default)] label: String,
    #[props(default)] axis: String,
    value: String,
    onchange: EventHandler<String>,
) -> Element {
    rsx! {
        label { class: if axis.is_empty() { "input wide" } else { "input" },
            if !axis.is_empty() {
                span { class: "axis {axis.to_lowercase()}", "{axis}" }
            }
            input {
                value,
                aria_label: if label.is_empty() { axis.clone() } else { label.clone() },
                onchange: move |event| onchange.call(event.value()),
            }
        }
    }
}

/// One of several values, from a list that opens.
#[component]
pub fn Select(label: String, options: Vec<[String; 2]>, value: String, onchange: EventHandler<String>) -> Element {
    rsx! {
        div { class: "field",
            label { "{label}" }
            div { class: "input wide",
                select { aria_label: label, onchange: move |event| onchange.call(event.value()),
                    for [id, name] in options {
                        option { value: "{id}", selected: id == value, "{name}" }
                    }
                }
            }
        }
    }
}
