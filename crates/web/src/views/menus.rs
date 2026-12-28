use decimal::Decimal;
use dioxus::prelude::*;
use editor::{
    Command, FaceStyle, Group, Layout, LineStyle, SnapSize, SnapValue, TextSide, ViewCount, Viewing, Viewpoint,
};
use tools::adding::Rules;
use tools::measure::Lengths;
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

use super::canvas::{Canvas, Sample};
use crate::app::{Overlay, use_app, use_viewing};
use crate::controls::{Icon, IconButton, Row, Switch};
use crate::inputs::Number;
use crate::popover::Menu;

fn command(id: &str) -> Option<Command> {
    editor::commands().find(|command| command.id == id)
}

/// Rows of commands in a menu. Those that switch something stay open and show whether it is on. `plain` is a part of
/// their titles that goes without saying here.
#[component]
fn Commands(ids: Vec<&'static str>, #[props(default)] plain: &'static str) -> Element {
    let title = |command: &Command| capital(&command.title.replacen(plain, "", 1));
    let mut app = use_app();
    let viewing = app.viewing.read();
    rsx! {
        for command in ids.into_iter().filter_map(command) {
            match command.is_on(&viewing) {
                Some(on) => rsx! {
                    Switch { key: "{command.id}", label: title(&command), on, onchange: move |_| app.run(command.id) }
                },
                None => rsx! {
                    Row {
                        key: "{command.id}",
                        text: title(&command),
                        hint: command.title,
                        note: app.settings.read().keys(&command).first().copied().unwrap_or_default().to_owned(),
                        onclick: move |()| {
                            app.overlay.set(None);
                            app.run(command.id);
                        },
                    }
                },
            }
        }
    }
}

/// Everything about one view.
#[component]
pub fn ViewMenu(eye: usize) -> Element {
    let mut app = use_app();
    // The commands belong to the view that was used last.
    use_hook(|| {
        app.viewing.with_mut(|viewing| viewing.enter(eye));
    });
    let now = use_viewing(|viewing| Viewpoint::of(&viewing.eye().camera).map(Viewpoint::name));
    rsx! {
        for viewpoint in Viewpoint::NAMED {
            Row {
                key: "{viewpoint.name()}",
                text: viewpoint.name(),
                on: now() == Some(viewpoint.name()),
                onclick: move |()| {
                    app.overlay.set(None);
                    app.viewing.with_mut(|viewing| viewing.eye_mut().look_from(viewpoint));
                },
            }
        }
        hr {}
        Commands { ids: vec!["fit-view", "lock-direction", "keep-part", "share-position", "share-zoom"] }
        hr {}
        Commands { ids: vec!["split-beside", "split-below", "turn-split", "close-view"] }
    }
}

/// How the views and the text share the page.
#[component]
pub fn LayoutMenu() -> Element {
    let mut app = use_app();
    let now = use_viewing(|viewing| {
        let count = [ViewCount::One, ViewCount::Two, ViewCount::Four]
            .into_iter()
            .find(|count| viewing.layout == Layout::even(*count));
        (count, viewing.places.text_side != TextSide::Below)
    });
    let (count, is_beside) = now();
    let is_old = count == Some(ViewCount::Four) && is_beside;
    let mut run = move |id: &'static str| {
        app.overlay.set(None);
        app.run(id);
    };
    let settings = app.settings.read();
    rsx! {
        Row { icon: "view-1", text: "One view", on: count == Some(ViewCount::One), onclick: move |()| run("one-view") }
        Row { icon: "view-2", text: "Two views", on: count == Some(ViewCount::Two), onclick: move |()| run("two-views") }
        Row {
            icon: "view-4",
            text: "Four views",
            on: count == Some(ViewCount::Four) && !is_old,
            onclick: move |()| run("four-views"),
        }
        Row {
            icon: "view-classic",
            text: "Four views, text beside",
            note: "as before",
            on: is_old,
            onclick: move |()| run("four-views-text-beside"),
        }
        for (at, layout) in settings.layouts.iter().enumerate() {
            div { key: "{layout.name}", class: "row saved",
                button {
                    onclick: move |_| {
                        let layout = app.settings.peek().layouts.get(at).cloned();
                        app.overlay.set(None);
                        if let Some(layout) = layout {
                            app.viewing.with_mut(|viewing| viewing.arrange_like(&layout.viewing));
                        }
                    },
                    "{layout.name}"
                }
                IconButton {
                    icon: "delete",
                    label: "Forget {layout.name}",
                    onclick: move |()| drop(app.settings.with_mut(|settings| settings.layouts.remove(at))),
                }
            }
        }
        Row { icon: "save", text: "Save this layout", onclick: move |()| run("save-layout") }
    }
}

/// What the view that was used last shows, with small pictures of the part.
#[component]
pub fn DisplayMenu() -> Element {
    let mut app = use_app();
    let width = use_viewing(|viewing| viewing.line_width);
    let unit = use_viewing(|viewing| viewing.unit);
    let grid = USUAL_GRID * unit().per_ldu();
    let display = use_viewing(|viewing| viewing.eye().display.clone());
    let shown = display.read();
    let faces = FaceStyle::ALL.map(|(style, id)| (id, style == shown.faces));
    let lines = LineStyle::ALL.map(|(style, id)| (id, style == shown.lines));
    let faces_looks = FaceStyle::ALL.map(|(style, _)| Style::Faces(style));
    let lines_looks = LineStyle::ALL.map(|(style, _)| Style::Lines(style));
    rsx! {
        Modes { title: "Faces", modes: faces.to_vec(), styles: faces_looks.to_vec() }
        Modes { title: "Lines", modes: lines.to_vec(), styles: lines_looks.to_vec() }
        Number {
            label: "Width of the lines",
            note: "pixels",
            value: decimal(width().into()),
            step: Decimal::new(5, 1),
            onchange: move |(value, _)| {
                app.viewing.with_mut(|viewing| viewing.line_width = between(value, 0, WIDEST) as f32);
            },
        }
        h3 { "Also show" }
        div { class: "two",
            // Only what is on or off: other commands begin like this too, such as the one that shows everything again.
            for (command, on) in editor::commands()
                .filter(|command| command.id.starts_with("show-"))
                .filter_map(|command| Some((command, command.is_on(&app.viewing.read())?)))
            {
                Switch {
                    key: "{command.id}",
                    label: command.title,
                    on,
                    onchange: move |_| app.run(command.id),
                }
            }
        }
        if shown.grid {
            Number {
                label: "Distance in the grid",
                note: "{unit().name()} at 1 % to 10 %",
                value: decimal(shown.grid_scale * grid),
                step: Decimal::ONE,
                onchange: move |(value, _)| {
                    let scale = between(value, 0, 1_000) / grid;
                    app.viewing.with_mut(|viewing| viewing.eye_mut().display.grid_scale = scale.max(0.1));
                },
            }
        }
        Row {
            icon: "colour",
            text: "Colours of the views",
            onclick: move |()| app.overlay.with_mut(|overlay| {
                if let Some(Overlay::Popover(popover)) = overlay {
                    *popover = popover.then(Menu::Tones);
                }
            }),
        }
    }
}

/// The widest lines, in pixels.
const WIDEST: i32 = 50;
/// How far the lines of the grid are apart if nobody changes it, in units of a part.
const USUAL_GRID: f64 = 50.0;

fn between(value: Decimal, least: i32, most: i32) -> f64 {
    value.clamp(least.into(), most.into()).to_f64()
}

/// A number for people, without traces of rounding.
fn decimal(value: f64) -> Decimal {
    Decimal::from_f64(value).round_places(4).stripped()
}

/// One way to draw a part.
#[derive(Clone, Copy, PartialEq)]
enum Style {
    Faces(FaceStyle),
    Lines(LineStyle),
}

impl Style {
    fn apply(self, viewing: &mut Viewing) {
        let display = &mut viewing.eye_mut().display;
        display.floor = false;
        match self {
            Self::Faces(style) => display.faces = style,
            Self::Lines(style) => display.lines = style,
        }
    }
}

/// How large a small picture is, in pixels of the screen.
const SAMPLE: [u32; 2] = [144, 108];

/// The look that depends on what the part says about its surfaces.
const STANDARD: &str = "faces-real";

/// Ways to draw the part, each with a small picture of it.
#[component]
fn Modes(title: String, modes: Vec<(&'static str, bool)>, styles: Vec<Style>) -> Element {
    let mut app = use_app();
    let canvas = use_context::<Canvas>();
    let mut places = use_signal(|| vec![None::<HtmlCanvasElement>; styles.len()]);
    // Turning the part turns the small pictures too.
    use_effect(move || {
        drop(app.editor.read());
        let viewing = app.viewing.read();
        let places = places.read();
        let samples = places.iter().zip(&styles).filter_map(|(place, style)| {
            let mut viewing = viewing.clone();
            style.apply(&mut viewing);
            Some(Sample { canvas: place.clone()?, viewing })
        });
        canvas.sample(samples.collect());
    });
    let [width, height] = SAMPLE;
    rsx! {
        h3 { "{title}" }
        div { class: "modes",
            for (at, (id, on)) in modes.into_iter().enumerate() {
                button {
                    key: "{id}",
                    class: if on { "on" },
                    aria_pressed: on,
                    onclick: move |_| {
                        app.run(id);
                        if id == STANDARD && !app.settings.peek().knows_standard {
                            app.say("Surfaces only look right here if the part says 0 BFC CERTIFY");
                            app.settings.write().knows_standard = true;
                        }
                    },
                    canvas {
                        width,
                        height,
                        onmounted: move |event| {
                            let element = event.downcast::<web_sys::Element>();
                            places.write()[at] = element.and_then(|element| element.dyn_ref().cloned());
                        },
                    }
                    {command(id).and_then(|command| command.title.split_once(": ")).map(|(_, name)| capital(name))}
                }
            }
        }
    }
}

fn capital(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// A part of a menu: what stands above it, how its commands begin that this can be left out, and their ids. An id that
/// ends in `-` stands for all commands that begin with it.
type Section = (&'static str, &'static str, &'static [&'static str]);

/// What the pointer can take, and how a selection grows.
#[component]
pub fn SelectMenu() -> Element {
    const SECTIONS: &[Section] = &[
        ("The pointer takes", " can be selected", &["select-kind-", "select-through"]),
        ("", "", &["select-any-kind", "select-no-kind"]),
        (
            "Select",
            "Select ",
            &["select-all", "select-shown", "select-inverse", "select-nothing", "select-isolated", "select-point"],
        ),
        ("What is like the selection", "Select ", &["select-same-", "take-colour"]),
        (
            "What is beside the selection",
            "Select ",
            &["select-touching", "select-connected", "select-alike", "select-only-colour", "select-options"],
        ),
        ("Hide", "", &["hide", "show-selected", "show-only", "show-until", "show-all"]),
    ];
    rsx! { Sections { group: Group::Select, sections: SECTIONS } }
}

/// Where the handles are, which way they point, and what the arrow keys do.
#[component]
pub fn HandlesMenu() -> Element {
    const SECTIONS: &[Section] = &[
        ("", "", &["act-all", "handles-follow", "global-axes", "move-neighbours", "keep-neighbours"]),
        (
            "Move the handles",
            "Handles ",
            &[
                "handles-to-middle",
                "handles-to-origin",
                "handles-to-point",
                "handles-to-edge",
                "handles-to-face",
                "handles-to-subpart",
            ],
        ),
        (
            "Turn the handles",
            "Turn the handles ",
            &["handles-to-axes", "handles-like-", "handles-toward-", "reverse-", "swap-"],
        ),
        ("Arrow keys", "Arrow keys ", &["step-x", "step-y", "step-z", "step-xy", "step-xz", "step-yz", "step-xyz"]),
        ("Subpart", "Selected subpart ", &["subpart-", "unscaled-"]),
        ("View", "", &["look-along-", "turn-around-"]),
        ("With the pointer, without a button", "", &["move-now", "rotate-now", "scale-now"]),
    ];
    rsx! { Sections { group: Group::Handles, sections: SECTIONS } }
}

#[component]
fn Sections(group: Group, sections: &'static [Section]) -> Element {
    let find = |wanted: &str| {
        let is_wanted = |id: &str| id == wanted || (wanted.ends_with('-') && id.starts_with(wanted));
        editor::commands().filter(move |command| command.group == group && is_wanted(command.id)).collect::<Vec<_>>()
    };
    rsx! {
        for (title, plain, wanted) in sections {
            if !title.is_empty() {
                h3 { "{title}" }
            }
            Commands { ids: wanted.iter().flat_map(|wanted| find(wanted)).map(|command| command.id).collect::<Vec<_>>(), plain }
        }
    }
}

/// What can be added, and how.
#[component]
pub fn AddMenu() -> Element {
    let mut app = use_app();
    let near = use_viewing(|viewing| (viewing.merge_distance, viewing.rules.apart));
    let (on_screen, in_part) = *near.read();
    let near = [
        ("Merge near points", "pixels on the screen, 0 for none", Decimal::from(i32::from(on_screen.unwrap_or(0)))),
        ("Merge near points in the part", "LDU, 0 for none", in_part),
    ];
    let of_group = || editor::commands().filter(|command| command.group == Group::Add);
    rsx! {
        div { class: "actions",
            for command in of_group() {
                if command.id.starts_with("add-") {
                    button {
                        key: "{command.id}",
                        title: command.title,
                        onclick: move |_| {
                            app.overlay.set(None);
                            app.run(command.id);
                        },
                        Icon { name: command.id.trim_start_matches("add-") }
                        {addition(command.title)}
                    }
                }
            }
        }
        hr {}
        for command in of_group() {
            if !command.id.starts_with("add-") {
                Switch {
                    key: "{command.id}",
                    label: command.title,
                    on: command.is_on(&app.viewing.read()).unwrap_or_default(),
                    onchange: move |_| app.run(command.id),
                }
            }
        }
        for (at, (label, note, value)) in near.into_iter().enumerate() {
            Number {
                key: "{at}",
                label,
                note,
                value,
                step: if at == 0 { Decimal::ONE } else { Decimal::new(1, 3) },
                onchange: move |(value, _): (Decimal, _)| app.viewing.with_mut(|viewing| {
                    match at {
                        0 => viewing.merge_distance = Some(value.to_f64() as u16).filter(|pixels| *pixels > 0),
                        _ => viewing.rules = Rules { apart: value, ..viewing.rules.clone() }.repaired(),
                    }
                }),
            }
        }
    }
}

/// The name of a thing in the title of the command that adds it.
fn addition(title: &str) -> String {
    let name = title.split_once(' ').map_or(title, |(_, name)| name);
    capital(name.trim_start_matches("a ").trim_end_matches('s'))
}

/// A length in every unit. Changing one changes all.
#[component]
pub fn UnitsMenu() -> Element {
    let mut lengths = use_signal(|| Lengths::from_ldu(Decimal::ZERO));
    let shown = lengths();
    let units = [
        ("LDU", shown.ldu, Lengths::from_ldu as fn(Decimal) -> Lengths),
        ("Millimetres", shown.mm, Lengths::from_mm),
        ("Studs", shown.studs, Lengths::from_studs),
        ("Inches", shown.inches, Lengths::from_inches),
    ];
    rsx! {
        for (label, value, convert) in units {
            Number {
                key: "{label}",
                label,
                value: value.round_places(8).stripped(),
                step: Decimal::ONE,
                onchange: move |(value, _): (Decimal, _)| lengths.set(convert(value.clamp(-MOST_LENGTH, MOST_LENGTH))),
            }
        }
    }
}

/// The longest length that can be converted.
const MOST_LENGTH: Decimal = Decimal::new(999_999_999_999, 8);

/// How far the steps of a movement go.
#[component]
pub fn SnapMenu() -> Element {
    let mut app = use_app();
    let snap = use_viewing(|viewing| viewing.snap.clone());
    let sizes = [
        (SnapSize::Fine, "Fine"),
        (SnapSize::Medium, "Medium"),
        (SnapSize::Coarse, "Coarse"),
        (SnapSize::Plate, "Plate"),
    ];
    let shown = snap.read();
    let steps = shown.steps().clone();
    let values = [
        (SnapValue::Shift, "Move", steps.shift),
        (SnapValue::Turn, "Turn °", steps.turn),
        (SnapValue::Scale, "Scale ×", steps.scale),
        (SnapValue::Length, "Scale this length step by step, 0 for none", shown.length.unwrap_or_default()),
    ];
    rsx! {
        for (size, name) in sizes {
            Row {
                key: "{name}",
                text: name,
                note: if size == SnapSize::Plate { "10, 8 LDU".to_owned() } else { format!("{} LDU", shown.steps[size as usize].shift) },
                on: shown.size == size,
                onclick: move |()| app.viewing.with_mut(|viewing| viewing.snap.size = size),
            }
        }
        hr {}
        div { class: "steps",
            for (which, label, value) in values {
                Number {
                    key: "{label}",
                    label,
                    value,
                    step: which.range()[0].max(Decimal::new(1, 2)),
                    onchange: move |(value, _)| app.viewing.with_mut(|viewing| viewing.snap.set(which, value)),
                }
            }
        }
        Row {
            icon: "undo",
            text: "Usual steps of this size",
            onclick: move |()| app.viewing.with_mut(|viewing| viewing.snap.reset(viewing.snap.size)),
        }
    }
}
