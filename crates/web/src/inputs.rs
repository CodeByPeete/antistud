//! Values that somebody types, drags or turns.

use decimal::{Decimal, evaluate};
use dioxus::prelude::*;
use editor::Step;
use tools::{Kind, Meant, Typed, stepped, typed};
use wasm_bindgen::JsCast;

use crate::app::{App, use_app};
use crate::controls::{Icon, capture};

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
/// The numbers of points and all others that have no other limits.
const ANY_NUMBER: Kind = Kind::Point(Meant::Place);

/// A word or letter that changes a number when somebody drags it to the side.
#[component]
pub fn Grab(
    #[props(default)] class: String,
    value: String,
    kind: Kind,
    /// How far one step goes for a length.
    step: Decimal,
    onchange: EventHandler<Given>,
    children: Element,
) -> Element {
    /// Where the pointer was and what the value was when the drag began, and how many steps it went.
    #[derive(Clone)]
    struct Drag {
        pointer: f64,
        value: String,
        steps: Option<i32>,
    }
    let mut drag = use_signal(|| None::<Drag>);
    let press = move |event: PointerEvent| {
        event.prevent_default();
        capture(&event);
        drag.set(Some(Drag { pointer: event.client_coordinates().x, value: value.clone(), steps: None }));
    };
    let moved = move |event: PointerEvent| {
        let Some(Drag { pointer, value, steps }) = drag() else { return };
        let now = ((event.client_coordinates().x - pointer) / PIXELS_PER_STEP) as i32;
        if steps.unwrap_or_default() != now {
            if let Some(text) = stepped(&value, &kind, now, step) {
                onchange.call(Given { text, step: if steps.is_none() { Step::New } else { Step::Same } });
            }
            drag.set(Some(Drag { pointer, value, steps: Some(now) }));
        }
    };
    rsx! {
        span {
            class: "grab {class}",
            onpointerdown: press,
            onpointermove: moved,
            onpointerup: move |_| drag.set(None),
            onpointercancel: move |_| drag.set(None),
            {children}
        }
    }
}

/// A value that is typed. `onchange` is told when it is finished: with Enter, or when somebody goes on to something
/// else. Numbers may be formulas and can also be changed with the arrow keys, the wheel, or by dragging the letter of
/// their axis.
#[component]
pub fn Input(
    #[props(default)] label: String,
    #[props(default)] axis: String,
    value: String,
    /// How far one step goes, for numbers.
    #[props(default)]
    step: Option<Decimal>,
    /// Which numbers it takes.
    #[props(default = ANY_NUMBER)]
    kind: Kind,
    /// What a number is measured in, behind it.
    #[props(default)]
    unit: String,
    /// Whether `onchange` is told about every letter, for something that isn't real yet.
    #[props(default)]
    live: bool,
    onchange: EventHandler<Given>,
) -> Element {
    // What is being typed, which may not be a value yet.
    let mut draft = use_signal(|| None::<String>);
    let mut is_wrong = use_signal(|| false);
    let mut has_focus = use_signal(|| false);
    let mut is_turning = use_signal(|| false);
    let give = {
        let value = value.clone();
        move |text: String, step| {
            if text != value {
                onchange.call(Given { text, step });
            }
        }
    };
    let finish = use_callback({
        let give = give.clone();
        move |()| {
            let Some(text) = draft.peek().clone() else { return };
            match step.map(|_| typed(&text, &kind, true)) {
                None => give(text, Step::New),
                Some(Typed::Number(text)) => give(text, Step::New),
                Some(_) => return is_wrong.set(true),
            }
            draft.set(None);
        }
    });
    let type_in = {
        let give = give.clone();
        move |event: FormEvent| {
            let text = event.value();
            draft.set(Some(text.clone()));
            is_wrong.set(false);
            if live {
                match step.map(|_| typed(&text, &kind, false)) {
                    None => give(text, Step::New),
                    Some(Typed::Number(text)) => give(text, Step::New),
                    Some(_) => {}
                }
            }
        }
    };
    let go = {
        let value = value.clone();
        move |steps: i32, held: Modifiers, same: Step| {
            let steps = if held.shift() { 10 * steps } else { steps };
            if let Some(text) = step.and_then(|step| stepped(&value, &kind, steps, step)) {
                draft.set(None);
                is_wrong.set(false);
                give(text, same);
            }
        }
    };
    let key = {
        let mut go = go.clone();
        move |event: KeyboardEvent| match event.key() {
            Key::Enter if draft.peek().is_some() => {
                // What was typed is a value already, unless it is still a formula, so Enter may do more.
                let is_value = |text: &str| step.is_none() || text.parse::<Decimal>().is_ok();
                let is_known = live && draft.peek().as_deref().is_some_and(is_value);
                if !is_known {
                    event.prevent_default();
                }
                finish.call(());
            }
            key @ (Key::ArrowUp | Key::ArrowDown) if step.is_some() => {
                event.prevent_default();
                go(if key == Key::ArrowUp { 1 } else { -1 }, event.modifiers(), Step::New);
            }
            _ => {}
        }
    };
    let turn = {
        let mut go = go;
        move |event: WheelEvent| {
            // Without the focus the wheel belongs to the page.
            if has_focus() && step.is_some() {
                event.prevent_default();
                let up = event.delta().strip_units().y < 0.0;
                go(if up { 1 } else { -1 }, event.modifiers(), if is_turning() { Step::Same } else { Step::New });
                is_turning.set(true);
            }
        }
    };
    // The first click takes all of it, the next one sets the cursor.
    let press = move |event: MouseEvent| {
        if !has_focus()
            && let Some(input) = event.data().downcast::<web_sys::MouseEvent>().and_then(|event| text_field(event))
        {
            event.prevent_default();
            let _ = input.focus();
        }
    };
    let limits = match kind {
        _ if step.is_none() => String::new(),
        Kind::Number { least, most, .. } => format!("{least} to {most}"),
        Kind::Whole { least, most } => format!("{least} to {most}"),
        _ => String::new(),
    };
    rsx! {
        label { class: if axis.is_empty() { "input wide" } else { "input" }, title: limits,
            if let Some(step) = step.filter(|_| !axis.is_empty()) {
                Grab { class: "axis {axis.to_lowercase()}", value: value.clone(), kind, step, onchange, "{axis}" }
            }
            input {
                value: draft().unwrap_or(value),
                inputmode: if step.is_some() { "decimal" },
                aria_label: if label.is_empty() { axis.clone() } else { label.clone() },
                aria_invalid: is_wrong(),
                onmousedown: press,
                onfocus: move |event| {
                    has_focus.set(true);
                    if let Some(input) = event.data().downcast::<web_sys::FocusEvent>().and_then(|event| text_field(event))
                    {
                        input.select();
                    }
                },
                onblur: move |_| {
                    finish.call(());
                    // What can't be calculated is left out, the last value counts.
                    draft.set(None);
                    is_wrong.set(false);
                    has_focus.set(false);
                    is_turning.set(false);
                },
                onkeydown: key,
                oninput: type_in,
                onwheel: turn,
            }
            if is_wrong() {
                span { class: "wrong", title: "This can't be calculated", Icon { name: "problem" } }
            } else if !unit.is_empty() {
                small { "{unit}" }
            }
        }
    }
}

/// Where somebody types who caused this event.
fn text_field(event: &web_sys::Event) -> Option<web_sys::HtmlInputElement> {
    event.target()?.dyn_into().ok()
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

/// A number between two others that aren't far away from each other: to be dragged, or typed.
#[component]
pub fn Slider(
    label: String,
    #[props(default)] help: String,
    value: String,
    kind: Kind,
    unit: String,
    onchange: EventHandler<String>,
) -> Element {
    let [least, most] = match kind {
        Kind::Number { least, most, .. } => [least.to_f64(), most.to_f64()],
        Kind::Whole { least, most } => [least.into(), most.into()],
        _ => [0.0, 1.0],
    };
    let part = 100.0 * (value.parse::<Decimal>().map_or(0.0, Decimal::to_f64) - least) / (most - least);
    rsx! {
        div { class: "field", title: help,
            div { class: "beside",
                Grab { value: value.clone(), kind, step: Decimal::ONE, onchange: move |given: Given| onchange.call(given.text), "{label}" }
                Input {
                    label: label.clone(),
                    value: value.clone(),
                    step: Decimal::ONE,
                    kind,
                    unit,
                    live: true,
                    onchange: move |given: Given| onchange.call(given.text),
                }
            }
            input {
                r#type: "range",
                aria_label: label,
                min: least,
                max: most,
                value,
                style: "--p: {part}%",
                oninput: move |event| onchange.call(event.value()),
            }
        }
    }
}
