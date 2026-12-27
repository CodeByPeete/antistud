use dioxus::prelude::*;
use wasm_bindgen::JsCast;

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
pub fn Tabs(label: String, names: Vec<String>, chosen: usize, onchoose: EventHandler<usize>) -> Element {
    rsx! {
        div { class: "tabs", role: "tablist", aria_label: label,
            for (at, name) in names.into_iter().enumerate() {
                button {
                    role: "tab",
                    class: if at == chosen { "on" },
                    aria_selected: at == chosen,
                    onclick: move |_| onchoose.call(at),
                    "{name}"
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
        button { class: if on { "row on" } else { "row" }, title: hint, onclick: move |_| onclick.call(()),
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

/// Moves the focus to the element before or after the one that has it, over everything that can't have it.
pub fn focus_beside(step: Beside) {
    let mut element = web_sys::window().and_then(|window| window.document()?.active_element());
    while let Some(next) = element.and_then(|element| match step {
        Beside::Before => element.previous_element_sibling(),
        Beside::After => element.next_element_sibling(),
    }) {
        if next.matches("button:not(:disabled)").unwrap_or(false)
            && let Some(next) = next.dyn_ref::<web_sys::HtmlElement>()
        {
            // It only fails for things that aren't on the page.
            let _ = next.focus();
            return;
        }
        element = Some(next);
    }
}

/// Which way the focus goes in a list.
#[derive(Clone, Copy, Debug)]
pub enum Beside {
    /// Up.
    Before,
    /// Down.
    After,
}

/// Lets a pointer that was pressed on an element reach others.
pub fn release_pointer(event: &PointerEvent) {
    let pressed = event.downcast::<web_sys::PointerEvent>();
    let element = pressed.and_then(|event| event.target()?.dyn_into::<web_sys::Element>().ok());
    if let Some(element) = element.filter(|element| element.has_pointer_capture(event.pointer_id())) {
        let _ = element.release_pointer_capture(event.pointer_id());
    }
}
