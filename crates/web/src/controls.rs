use decimal::{Decimal, evaluate};
use dioxus::html::geometry::ElementPoint;
use dioxus::prelude::*;
use editor::Step;
use wasm_bindgen::JsCast;

use crate::app::{App, use_app};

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

/// A value that somebody gave.
#[derive(Clone, Debug, PartialEq)]
pub struct Given {
    /// What was typed, or where the drag is.
    pub text: String,
    /// Whether it goes on with the same drag, so that all of it is one step for undo.
    pub step: Step,
}

/// How many pixels a drag goes for one step.
const PIXELS_PER_STEP: f64 = 4.0;

/// A value that is typed. `onchange` is told when it is finished. A number can also be changed with the arrow keys, or
/// by dragging the letter of its axis.
#[component]
pub fn Input(
    #[props(default)] label: String,
    #[props(default)] axis: String,
    value: String,
    /// How far one step goes, for numbers.
    #[props(default)]
    step: Option<Decimal>,
    onchange: EventHandler<Given>,
) -> Element {
    /// Where the pointer was and what the value was when the drag began, and how many steps it went.
    #[derive(Clone, Copy)]
    struct Drag {
        pointer: f64,
        value: Decimal,
        steps: Option<i32>,
    }
    let mut drag = use_signal(|| None::<Drag>);
    // What is typed stays when the page around it changes.
    let mut typed = use_signal(|| None::<String>);
    let number = value.parse::<Decimal>().ok().zip(step);
    let give = move |value: Decimal, step| onchange.call(Given { text: value.stripped().to_string(), step });
    let press = move |event: PointerEvent| {
        if let Some((value, _)) = number {
            event.prevent_default();
            capture(&event);
            drag.set(Some(Drag { pointer: event.client_coordinates().x, value, steps: None }));
        }
    };
    let moved = move |event: PointerEvent| {
        let Some((Drag { pointer, value, steps }, step)) = drag().zip(step) else { return };
        let now = ((event.client_coordinates().x - pointer) / PIXELS_PER_STEP) as i32;
        if steps.unwrap_or_default() != now {
            drag.set(Some(Drag { pointer, value, steps: Some(now) }));
            give(value + step * Decimal::from(now), if steps.is_none() { Step::New } else { Step::Same });
        }
    };
    let key = move |event: KeyboardEvent| {
        let direction = match event.key() {
            Key::ArrowUp => Decimal::ONE,
            Key::ArrowDown => -Decimal::ONE,
            _ => return,
        };
        if let Some((value, step)) = number {
            event.prevent_default();
            // It goes on from what stands there, even if nobody finished that.
            let value = typed.take().and_then(|typed| evaluate(&typed, &|_| None).ok()).unwrap_or(value);
            give(value + step * direction, Step::New);
        }
    };
    rsx! {
        label { class: if axis.is_empty() { "input wide" } else { "input" },
            if !axis.is_empty() {
                span {
                    class: "axis {axis.to_lowercase()}",
                    onpointerdown: press,
                    onpointermove: moved,
                    onpointerup: move |_| drag.set(None),
                    onpointercancel: move |_| drag.set(None),
                    "{axis}"
                }
            }
            input {
                value: typed().unwrap_or(value),
                inputmode: if step.is_some() { "decimal" },
                aria_label: if label.is_empty() { axis.clone() } else { label.clone() },
                onkeydown: key,
                oninput: move |event| typed.set(Some(event.value())),
                onchange: move |event| {
                    typed.set(None);
                    onchange.call(Given { text: event.value(), step: Step::New });
                },
                onblur: move |_| typed.set(None),
            }
        }
    }
}

/// One number with its name above.
#[component]
pub fn Number(
    label: String,
    #[props(default)] note: String,
    value: Decimal,
    step: Decimal,
    onchange: EventHandler<(Decimal, Step)>,
) -> Element {
    let app = use_app();
    rsx! {
        div { class: "field",
            label { "{label}" small { "{note}" } }
            Input {
                label,
                value: value.to_string(),
                step,
                onchange: move |given: Given| {
                    if let Some(value) = number(app, &given.text) {
                        onchange.call((value, given.step));
                    }
                },
            }
        }
    }
}

/// What a typed formula gives.
pub fn number(app: App, text: &str) -> Option<Decimal> {
    evaluate(text, &|_| None).map_err(|error| app.say(error.to_string())).ok()
}

/// Lets an element hear a pointer that is pressed on it even outside of it.
pub fn capture(event: &PointerEvent) {
    if let Some(pressed) = event.data().downcast::<web_sys::PointerEvent>()
        && let Some(element) = pressed.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok())
    {
        // Without it, only moves outside of the element are missed.
        let _ = element.set_pointer_capture(pressed.pointer_id());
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

/// How far a divider can be pulled out of its line, and how far it bends towards a pointer that only rests on it.
const PULLS: [f64; 2] = [22.0, 5.0];
/// How far a key moves a divider, in pixels.
const KEY_STEP: f64 = 16.0;

/// A line between two places that can be dragged, or moved with the arrow keys. It bends towards the pointer.
#[component]
pub fn Splitter(
    label: String,
    /// Whether it stands upright, between places side by side.
    #[props(default)]
    upright: bool,
    /// Where it is: the style of its element, which is 16 pixels wide.
    style: String,
    /// The size of the place that it changes, in pixels.
    value: f64,
    /// Whether that place becomes larger to the left or upwards.
    #[props(default)]
    reversed: bool,
    /// Gets the size that is wanted. What is possible is up to the place.
    onchange: EventHandler<f64>,
) -> Element {
    /// Where the pointer was and how large the place was when the drag began.
    #[derive(Clone, Copy)]
    struct Start {
        pointer: f64,
        value: f64,
    }
    let mut start = use_signal(|| None::<Start>);
    // How far along the line the pointer is, and how far the line is pulled to it.
    let mut bend = use_signal(|| None::<[f64; 2]>);
    let direction = if reversed { -1.0 } else { 1.0 };
    let across = move |x: f64, y: f64| if upright { x } else { y };
    let near = move |point: ElementPoint, most: f64| {
        let (along, off) = if upright { (point.y, point.x) } else { (point.x, point.y) };
        [along, ((off - 8.0) * 0.7).clamp(-most, most)]
    };
    let press = move |event: PointerEvent| {
        capture(&event);
        let point = event.client_coordinates();
        start.set(Some(Start { pointer: across(point.x, point.y), value }));
    };
    let moved = move |event: PointerEvent| {
        let most = PULLS[usize::from(start().is_none())];
        bend.set(Some(near(event.element_coordinates(), most)));
        if let Some(Start { pointer, value }) = start() {
            let point = event.client_coordinates();
            onchange.call(value + direction * (across(point.x, point.y) - pointer));
        }
    };
    let key = move |event: KeyboardEvent| {
        let step = match event.key() {
            Key::ArrowLeft if upright => -KEY_STEP,
            Key::ArrowRight if upright => KEY_STEP,
            Key::ArrowUp if !upright => -KEY_STEP,
            Key::ArrowDown if !upright => KEY_STEP,
            _ => return,
        };
        event.prevent_default();
        event.stop_propagation();
        onchange.call(value + direction * step);
    };
    let [at, pull] = bend().unwrap_or_default();
    let point = |along: f64, off: f64| {
        let (along, off) = (at + along, off + 8.0);
        if upright { format!("{off:.1} {along:.1}") } else { format!("{along:.1} {off:.1}") }
    };
    let curve = [(-70.0, 0.0), (-28.0, 0.0), (-28.0, pull), (0.0, pull), (28.0, pull), (28.0, 0.0), (70.0, 0.0)];
    let [from, a, b, middle, c, d, to] = curve.map(|(along, off)| point(along, off));
    let path = format!("M{from}C{a} {b} {middle}C{c} {d} {to}");
    let (x, y) = if upright { (6.0 + pull, at - 14.0) } else { (at - 14.0, 6.0 + pull) };
    let (width, height) = if upright { (4, 28) } else { (28, 4) };
    rsx! {
        div {
            class: if start().is_some() { "divider hot" } else { "divider" },
            class: if upright { "upright" },
            style,
            role: "separator",
            tabindex: 0,
            aria_label: label,
            aria_orientation: if upright { "vertical" } else { "horizontal" },
            aria_valuenow: "{value:.0}",
            onpointerdown: press,
            onpointermove: moved,
            onpointerup: move |_| {
                start.set(None);
                bend.set(None);
            },
            onpointercancel: move |_| start.set(None),
            onpointerleave: move |_| {
                if start().is_none() {
                    bend.set(None);
                }
            },
            onkeydown: key,
            if bend().is_some() {
                svg {
                    path { d: path }
                    rect { x, y, width, height, rx: 2 }
                }
            }
        }
    }
}
