use dioxus::prelude::*;
use wasm_bindgen::JsCast;

use crate::device::beside;

/// A picture from `icons.svg`, in the colour of the text.
#[component]
pub fn Icon(name: String) -> Element {
    let icons = beside("icons.svg");
    rsx! {
        svg { class: "icon", "aria-hidden": "true",
            r#use { href: "{icons}#{name}" }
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
    onclick: EventHandler,
) -> Element {
    rsx! {
        button {
            class: if on { "row on" } else { "row" },
            title: hint,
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
        // Without its type, Enter anywhere in a form would press it.
        button { r#type: "button", class: "switch", role: "switch", aria_checked: on, onclick: move |_| onchange.call(!on),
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
    /// What is shown in place of the number.
    #[props(default)]
    shown: Option<String>,
    onchange: EventHandler<f64>,
) -> Element {
    let shown = shown.unwrap_or_else(|| format!("{value}{unit}"));
    let part = 100.0 * (value - least) / (most - least);
    rsx! {
        div { class: "field",
            label { "{label}" b { "{shown}" } }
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
    // What is typed stays when the page around it changes.
    let mut typed = use_signal(|| None::<String>);
    rsx! {
        label { class: if axis.is_empty() { "input wide" } else { "input" },
            if !axis.is_empty() {
                span { class: "axis {axis.to_lowercase()}", "{axis}" }
            }
            input {
                value: typed().unwrap_or(value),
                aria_label: if label.is_empty() { axis.clone() } else { label.clone() },
                oninput: move |event| typed.set(Some(event.value())),
                onchange: move |event| {
                    typed.set(None);
                    onchange.call(event.value());
                },
                onblur: move |_| typed.set(None),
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

/// A field that finds something in a list.
#[component]
pub fn SearchField(
    #[props(default = "Search".into())] label: String,
    hint: String,
    /// What is typed.
    words: Signal<String>,
    #[props(default)] takes_focus: bool,
) -> Element {
    rsx! {
        div { class: "input wide find",
            Icon { name: "search" }
            input {
                aria_label: label,
                placeholder: hint,
                r#type: "search",
                value: "{words}",
                onmounted: move |event| async move {
                    if takes_focus {
                        drop(event.set_focus(true).await);
                    }
                },
                oninput: move |event| words.set(event.value()),
            }
        }
    }
}

/// Lets the arrows up and down go through the rows of a list.
pub fn walk_rows(event: KeyboardEvent) {
    let (is_up, is_down) = (event.key() == Key::ArrowUp, event.key() == Key::ArrowDown);
    if !is_up && !is_down {
        return;
    }
    event.prevent_default();
    event.stop_propagation();
    let focused = web_sys::window().and_then(|window| window.document()?.active_element());
    let Some(focused) = focused.and_then(|focused| focused.closest(".row, .with-button").ok()?) else { return };
    let rows = focused.closest("[role=group], [role=menu]").ok().flatten();
    let rows = rows.and_then(|list| list.query_selector_all(".row:not(:disabled)").ok());
    let rows: Vec<web_sys::HtmlElement> =
        rows.iter().flat_map(|rows| (0..rows.length()).filter_map(|at| rows.item(at)?.dyn_into().ok())).collect();
    let Some(at) = rows.iter().position(|row| focused.contains(Some(row))) else { return };
    let next = if is_down { rows.get(at + 1) } else { at.checked_sub(1).and_then(|at| rows.get(at)) };
    if let Some(next) = next {
        // It only fails for things that aren't on the page.
        let _ = next.focus();
    }
}

/// Lets a pointer that was pressed on an element reach others.
pub fn release_pointer(event: &PointerEvent) {
    let pressed = event.downcast::<web_sys::PointerEvent>();
    let element = pressed.and_then(|event| event.target()?.dyn_into::<web_sys::Element>().ok());
    if let Some(element) = element.filter(|element| element.has_pointer_capture(event.pointer_id())) {
        let _ = element.release_pointer_capture(event.pointer_id());
    }
}
