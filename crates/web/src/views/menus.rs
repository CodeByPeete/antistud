use decimal::Decimal;
use dioxus::prelude::*;
use editor::{
    Command, FaceStyle, Group, Layout, LineStyle, SnapSize, SnapValue, TextSide, ViewCount, Viewing, Viewpoint,
};
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

use super::canvas::{Canvas, Sample};
use crate::app::{use_app, use_viewing};
use crate::controls::{Icon, IconButton, Number, Row, Switch};

fn command(id: &str) -> Option<Command> {
    editor::commands().find(|command| command.id == id)
}

/// Rows of commands in a menu. Those that switch something stay open and show whether it is on.
#[component]
fn Commands(ids: Vec<&'static str>) -> Element {
    let mut app = use_app();
    let viewing = app.viewing.read();
    rsx! {
        for command in ids.into_iter().filter_map(command) {
            match command.is_on(&app.editor.read(), &viewing) {
                Some(on) => rsx! {
                    Switch { key: "{command.id}", label: command.title, on, onchange: move |_| app.run(command.id) }
                },
                None => rsx! {
                    Row {
                        key: "{command.id}",
                        text: command.title,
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
    let app = use_app();
    let display = use_viewing(|viewing| viewing.eye().display.clone());
    let shown = display.read();
    let faces = FaceStyle::ALL.map(|(style, id)| (id, style == shown.faces));
    let lines = LineStyle::ALL.map(|(style, id)| (id, style == shown.lines));
    let faces_looks = FaceStyle::ALL.map(|(style, _)| Style::Faces(style));
    let lines_looks = LineStyle::ALL.map(|(style, _)| Style::Lines(style));
    rsx! {
        Modes { title: "Faces", modes: faces.to_vec(), styles: faces_looks.to_vec() }
        Modes { title: "Lines", modes: lines.to_vec(), styles: lines_looks.to_vec() }
        h3 { "Also show" }
        div { class: "two",
            for command in editor::commands().filter(|command| command.id.starts_with("show-")) {
                Switch {
                    key: "{command.id}",
                    label: command.title,
                    on: command.is_on(&app.editor.read(), &app.viewing.read()).unwrap_or_default(),
                    onchange: move |_| app.run(command.id),
                }
            }
        }
    }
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

/// Ways to draw the part, each with a small picture of it.
#[component]
fn Modes(title: String, modes: Vec<(&'static str, bool)>, styles: Vec<Style>) -> Element {
    let app = use_app();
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
                    onclick: move |_| app.run(id),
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

/// All commands of a group: first what they do, then what they switch.
#[component]
pub fn GroupMenu(group: Group) -> Element {
    let app = use_app();
    let viewing = app.viewing.peek();
    let commands = editor::commands().filter(|command| command.group == group);
    let (switches, others): (Vec<_>, Vec<_>) =
        commands.partition(|command| command.is_on(&app.editor.peek(), &viewing).is_some());
    let ids = |commands: Vec<Command>| commands.iter().map(|command| command.id).collect::<Vec<_>>();
    rsx! {
        Commands { ids: ids(others) }
        if !switches.is_empty() {
            hr {}
            Commands { ids: ids(switches) }
        }
    }
}

/// What can be added.
#[component]
pub fn AddMenu() -> Element {
    let mut app = use_app();
    rsx! {
        div { class: "actions",
            for command in editor::commands().filter(|command| command.group == Group::Add) {
                if command.is_on(&app.editor.read(), &app.viewing.read()).is_none() {
                    button {
                        key: "{command.id}",
                        title: command.title,
                        onclick: move |_| {
                            app.overlay.set(None);
                            app.run(command.id);
                        },
                        Icon { name: command.id.trim_start_matches("add-") }
                        {capital(command.title.trim_start_matches("Add ").trim_start_matches("a ").trim_start_matches("an "))}
                    }
                }
            }
        }
    }
}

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
        (SnapValue::Length, "Scale this length step by step, 0 for none", shown.length),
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
