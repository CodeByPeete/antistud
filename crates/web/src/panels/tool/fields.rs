use decimal::Decimal;
use dioxus::prelude::*;
use ldraw::{Colour, Point};
use tools::{Axes, Field, Kind, Meant, SettingValue, Setup, Start, Unit, direction, spherical};

use crate::app::{App, use_app, use_viewing};
use crate::controls::{IconButton, Row, Select, Switch, Tabs};
use crate::inputs::{Given, Grab, Input, Slider};
use crate::panels::colours::{Swatches, described};
use crate::panels::tool::fonts::FontField;
use crate::popover::{Menu, MenuButton};

const AXES: [&str; 3] = ["X", "Y", "Z"];
/// A slider has a place for every number up to here.
const SLIDES: u32 = 100;

/// The settings of a tool or a command that count now.
#[component]
pub fn Fields(
    fields: &'static [Field],
    setup: Setup,
    /// Gets the name of a setting and its new value.
    onchange: EventHandler<(&'static str, String)>,
) -> Element {
    // The angle that is shown as a picture is the one that somebody has changed last.
    let mut last = use_signal(|| None::<&'static str>);
    let fields = fields.iter().filter(|field| field.counts(fields, &setup));
    let bends = fields.clone().filter(|field| is_bend(&field.kind)).collect::<Vec<_>>();
    let shown = bends.iter().find(|field| Some(field.id) == last()).or(bends.last()).map(|field| field.id);
    let value = |id: &str| setup.get(id).cloned().unwrap_or_default();
    rsx! {
        if let Some(shown) = shown {
            Hinge { degrees: value(shown).parse::<Decimal>().map_or(0.0, Decimal::to_f64) }
        }
        for field in fields {
            Setting {
                key: "{field.id}",
                field: *field,
                value: value(field.id),
                onchange: move |value| {
                    last.set(Some(field.id));
                    onchange.call((field.id, value));
                },
            }
        }
    }
}

/// Whether it is the angle between two surfaces.
fn is_bend(kind: &Kind) -> bool {
    let straight = Decimal::new(180, 0);
    matches!(kind, Kind::Number { least, most, unit: Unit::Angle } if !least.is_negative() && *most <= straight)
}

/// Two surfaces that meet at an angle.
#[component]
fn Hinge(degrees: f64) -> Element {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (x, y) = (84.0 + 58.0 * cos, 22.0 + 58.0 * sin * 0.62);
    rsx! {
        svg { class: "hinge", "viewBox": "0 0 208 72", "aria-hidden": "true",
            path { d: "M26 22h58l14 14H40z" }
            path { d: "M84 22 {x:.1} {y:.1}l14 14L98 36z" }
            path { class: "edge", d: "M84 22l14 14" }
        }
    }
}

/// Changes a setting of the tool that is tried.
pub fn set(mut app: App, field: &str, value: String) {
    let mut viewing = app.viewing.peek().clone();
    if app.change(|editor| editor.set(&mut viewing, field, value)).is_some() {
        app.viewing.set(viewing);
    }
}

#[component]
fn Setting(field: Field, value: String, onchange: EventHandler<String>) -> Element {
    let grid = use_viewing(|viewing| viewing.snap.steps().shift);
    let set = move |value: String| onchange.call(value);
    let give = move |given: Given| set(given.text);
    let Field { label, help, kind, .. } = field;
    match kind {
        Kind::Switch => rsx! {
            Switch { label, help, on: value == "true", onchange: move |on: bool| set(on.to_string()) }
        },
        Kind::Choice(choices) if choices.iter().map(|choice| choice.label.len()).sum::<usize>() <= 24 => rsx! {
            div { class: "field", title: help,
                label { "{label}" }
                Tabs {
                    label,
                    names: choices.iter().map(|choice| choice.label.to_owned()).collect::<Vec<_>>(),
                    chosen: choices.iter().position(|choice| choice.id == value),
                    onchoose: move |at: usize| set(choices[at].id.to_owned()),
                }
            }
        },
        Kind::Choice(choices) => rsx! {
            Select {
                label,
                help,
                options: choices.iter().map(|choice| [choice.id.to_owned(), choice.label.to_owned()]).collect::<Vec<_>>(),
                value,
                onchange: set,
            }
        },
        Kind::Number { unit, .. } => {
            let sign = ["", "", "°", "%"][unit as usize];
            if is_bend(&kind) || unit == Unit::Percent {
                rsx! { Slider { label, help, value, kind, unit: sign, onchange: set } }
            } else {
                rsx! { OneNumber { label, help, value, kind, unit: sign, step: grid(), onchange: set } }
            }
        }
        Kind::Whole { least, most } if most - least <= SLIDES => {
            rsx! { Slider { label, help, value, kind, unit: "", onchange: set } }
        }
        Kind::Whole { .. } => rsx! { OneNumber { label, help, value, kind, unit: "", step: grid(), onchange: set } },
        Kind::Text => rsx! {
            div { class: "field", title: help,
                label { "{label}" }
                Input { label, value, live: true, onchange: give }
            }
        },
        Kind::Font => rsx! { FontField { label, help, value, onchange: set } },
        Kind::Axes => rsx! { SomeAxes { label, help, value, onchange: set } },
        Kind::Colour => rsx! { OneColour { field, value } },
        Kind::Point(meant) => rsx! {
            div { class: "field", title: help,
                div { class: "beside",
                    label { "{label}" }
                    Offers { field }
                }
                Numbers { label, value: value.clone(), meant, onchange: set }
                if meant == Meant::Direction {
                    Spherical { label, value, onchange: set }
                }
            }
        },
        Kind::Frame => rsx! { Origin { field, value, onchange: set } },
        Kind::Segment => rsx! {
            div { class: "field", title: help,
                div { class: "beside",
                    label { "{label}" }
                    if value.is_empty() {
                        small { "None" }
                    } else {
                        IconButton { icon: "delete", label: "Take none", onclick: move |()| set(String::new()) }
                    }
                    Offers { field }
                }
                if !value.is_empty() {
                    Numbers { label, value: value.clone(), onchange: set }
                    Numbers { label, value, first: 3, onchange: set }
                }
            }
        },
    }
}

/// A number beside its name.
#[component]
fn OneNumber(
    label: String,
    help: String,
    value: String,
    kind: Kind,
    unit: String,
    step: Decimal,
    onchange: EventHandler<String>,
) -> Element {
    let give = move |given: Given| onchange.call(given.text);
    rsx! {
        div { class: "field", title: help,
            div { class: "beside",
                Grab { value: value.clone(), kind, step, onchange: give, "{label}" }
                Input { label, value, step, kind, unit, live: true, onchange: give }
            }
        }
    }
}

/// Three of the numbers in a value, along the axes.
#[component]
fn Numbers(
    label: String,
    value: String,
    /// Where they begin.
    #[props(default)]
    first: usize,
    #[props(default = Meant::Place)] meant: Meant,
    onchange: EventHandler<String>,
) -> Element {
    let steps = use_viewing(|viewing| viewing.snap.steps().clone());
    let step = match meant {
        Meant::Factor => steps.read().scale,
        Meant::Direction => Decimal::new(1, 1),
        _ => steps.read().shift,
    };
    let numbers = value.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    rsx! {
        div { class: "xyz",
            for (at, axis) in AXES.into_iter().enumerate() {
                Input {
                    key: "{axis}",
                    axis,
                    label: "{label} {axis}",
                    value: numbers.get(first + at).cloned().unwrap_or_default(),
                    step,
                    live: true,
                    onchange: {
                        let numbers = numbers.clone();
                        move |given: Given| {
                            let mut numbers = numbers.clone();
                            if let Some(number) = numbers.get_mut(first + at) {
                                *number = given.text;
                            }
                            onchange.call(numbers.join(" "));
                        }
                    },
                }
            }
        }
    }
}

/// A direction as its length, its angle from the z axis and its angle around it.
#[component]
fn Spherical(label: String, value: String, onchange: EventHandler<String>) -> Element {
    let around = Point::read(&value, &Kind::Point(Meant::Direction)).map(spherical).unwrap_or_default();
    rsx! {
        div { class: "xyz",
            for (at, (letter, name)) in [("r", "length"), ("θ", "angle from Z"), ("φ", "angle around Z")].into_iter().enumerate() {
                Input {
                    key: "{letter}",
                    axis: letter,
                    label: "{label}, {name}",
                    value: around[at].to_string(),
                    step: Decimal::ONE,
                    live: true,
                    onchange: move |given: Given| {
                        let mut around = around;
                        if let Ok(number) = given.text.parse() {
                            around[at] = number;
                            onchange.call(direction(around).write());
                        }
                    },
                }
            }
        }
    }
}

/// Which axes count.
#[component]
fn SomeAxes(label: String, help: String, value: String, onchange: EventHandler<String>) -> Element {
    let Axes(marked) = Axes::read(&value, &Kind::Axes).unwrap_or(Axes::NONE);
    rsx! {
        div { class: "field", title: help,
            div { class: "beside",
                label { "{label}" }
                div { class: "toggles", role: "group", aria_label: label,
                    for (at, axis) in AXES.into_iter().enumerate() {
                        button {
                            key: "{axis}",
                            r#type: "button",
                            class: "axis {axis.to_lowercase()}",
                            aria_label: axis,
                            aria_pressed: marked[at],
                            onclick: move |_| {
                                let mut marked = marked;
                                marked[at] = !marked[at];
                                onchange.call(Axes(marked).write());
                            },
                            "{axis}"
                        }
                    }
                }
            }
        }
    }
}

/// Where an origin is, and whose axes count.
#[component]
fn Origin(field: Field, value: String, onchange: EventHandler<String>) -> Element {
    let app = use_app();
    let offers = app.editor.read().offers(&app.viewing.read(), &field);
    let is_of_view = field.start == Some(Start::View);
    rsx! {
        div { class: "field", title: field.help,
            div { class: "beside",
                label { "{field.label}" }
                if is_of_view {
                    Offers { field }
                }
            }
            if !is_of_view {
                Tabs {
                    label: field.label,
                    names: offers.iter().map(|offer| offer.from.to_owned()).collect::<Vec<_>>(),
                    chosen: offers.iter().position(|offer| offer.value == value),
                    onchoose: move |at: usize| onchange.call(offers[at].value.clone()),
                }
            }
            Numbers { label: field.label, value, onchange }
        }
    }
}

/// What can be put into a field from around: at once if it is one thing, else from a menu.
#[component]
fn Offers(field: Field) -> Element {
    let app = use_app();
    if tried(app, field.id).is_none() {
        return rsx! {};
    }
    let offers = app.editor.read().offers(&app.viewing.read(), &field);
    match &offers[..] {
        [] => rsx! {},
        [offer] if !is_place(&field.kind) => {
            let value = offer.value.clone();
            rsx! {
                IconButton { icon: "take", label: offer.from, onclick: move |()| set(app, field.id, value.clone()) }
            }
        }
        _ => rsx! { MenuButton { menu: Menu::Offers(field.id), icon: "take" } },
    }
}

/// Whether the handles can be put there.
const fn is_place(kind: &Kind) -> bool {
    matches!(kind, Kind::Point(Meant::Place | Meant::PlaceIn { .. }))
}

/// The field with this name of the tool that is tried.
fn tried(app: App, field: &str) -> Option<Field> {
    let editor = app.editor.read();
    editor.part()?.trial()?.tool.fields.iter().find(|other| other.id == field).copied()
}

/// What can be put into a field, and where its place can go.
#[component]
pub fn OffersMenu(field: &'static str) -> Element {
    let mut app = use_app();
    let Some(field) = tried(app, field) else { return rsx! {} };
    rsx! {
        for offer in app.editor.read().offers(&app.viewing.read(), &field) {
            Row {
                key: "{offer.from}",
                text: offer.from,
                onclick: move |()| {
                    app.overlay.set(None);
                    set(app, field.id, offer.value.clone());
                },
            }
        }
        if is_place(&field.kind) {
            hr {}
            Row {
                text: "Put the handles here",
                onclick: move |()| {
                    app.overlay.set(None);
                    app.change(|editor| {
                        let mut pivot = editor.pivot();
                        pivot.offset = editor.place_in(&field).unwrap_or(pivot.offset);
                        editor.set_pivot(Some(pivot))
                    });
                },
            }
        }
    }
}

#[component]
fn OneColour(field: Field, value: String) -> Element {
    let app = use_app();
    let colour = Colour::parse(&value).unwrap_or(Colour::MAIN);
    let main = use_viewing(|viewing| viewing.main);
    let (name, [red, green, blue]) = described(app.editor.read().palette(), main(), colour);
    rsx! {
        div { class: "field", title: field.help,
            div { class: "beside",
                label { "{field.label}" }
                MenuButton { menu: Menu::Colour(field.id), text: name,
                    i { class: "chip", style: "background: rgb({red} {green} {blue})" }
                }
            }
        }
    }
}

/// The colours a field can have.
#[component]
pub fn ColourMenu(field: &'static str) -> Element {
    let mut app = use_app();
    let editor = app.editor.read();
    let trial = editor.part().and_then(|part| part.trial());
    let value = trial.and_then(|trial| trial.setup.get(field)).cloned().unwrap_or_default();
    let choose = move |colour: Colour| {
        app.overlay.set(None);
        set(app, field, colour.write());
    };
    rsx! {
        Swatches { chosen: Colour::parse(&value), onchoose: choose }
        h3 { "Any other" }
        div { class: "field",
            Input {
                label: "Number of a colour, or 0x2 with red, green and blue",
                value,
                onchange: move |given: Given| set(app, field, given.text.trim().to_owned()),
            }
        }
    }
}
