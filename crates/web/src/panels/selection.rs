use decimal::{Decimal, evaluate};
use dioxus::prelude::*;
use ldraw::{Meaning, ShapeKind};

use crate::app::{App, use_app};
use crate::controls::{Input, Switch};

/// What is selected, with everything that can be typed about it.
#[component]
pub fn SelectionPanel() -> Element {
    let mut app = use_app();
    let editor = app.editor.read();
    let Some(part) = editor.part() else { return rsx! { p { class: "note", "Open a part to begin." } } };
    let selection = part.selection();
    let neighbours = editor.moves_neighbours;
    let only = match selection.lines.iter().collect::<Vec<_>>()[..] {
        [id] if selection.points.is_empty() => part.document().line(*id),
        _ => None,
    };
    let title = match only {
        Some(line) => {
            let position = part.document().position(line.id()).unwrap_or_default() + 1;
            format!("{}, line {position}", kind(line.meaning()))
        }
        None if !selection.points.is_empty() => count(selection.points.len(), "point"),
        None if !selection.lines.is_empty() => count(selection.lines.len(), "line"),
        None => String::from("Nothing is selected"),
    };
    let points = only.and_then(|line| match line.meaning() {
        Meaning::Shape(shape) => Some((line.id(), (**shape).clone())),
        _ => None,
    });
    rsx! {
        h3 { "{title}" }
        if let Some((line, shape)) = points {
            div { class: "field",
                div { class: "coordinates",
                    i {}
                    for axis in ["X", "Y", "Z"] {
                        span { class: "axis {axis.to_lowercase()}", "{axis}" }
                    }
                    for (at, point) in shape.points().iter().enumerate() {
                        small { "{at + 1}" }
                        for (axis, value) in point.0.into_iter().enumerate() {
                            Input {
                                key: "{at}-{axis}",
                                label: format!("{} of point {}", ["X", "Y", "Z"][axis], at + 1),
                                value: value.to_string(),
                                onchange: {
                                    let shape = shape.clone();
                                    move |text: String| {
                                        let Some(value) = number(app, &text) else { return };
                                        let mut shape = shape.clone();
                                        shape.points_mut()[at][axis] = value;
                                        app.change(|editor| editor.rewrite(line, &shape.to_string()));
                                    }
                                },
                            }
                        }
                    }
                }
            }
        }
        Switch {
            label: "Move neighbours too",
            on: neighbours,
            onchange: move |on| app.editor.write().moves_neighbours = on,
        }
    }
}

/// What a typed formula gives.
fn number(app: App, text: &str) -> Option<Decimal> {
    evaluate(text, &|_| None).map_err(|error| app.say(error.to_string())).ok()
}

fn kind(meaning: &Meaning) -> &'static str {
    match meaning {
        Meaning::Reference(_) => "Subpart",
        Meaning::Shape(shape) => match shape.kind() {
            ShapeKind::Line => "Line",
            ShapeKind::Triangle => "Triangle",
            ShapeKind::Quad => "Quad",
            ShapeKind::Conditional => "Conditional line",
            ShapeKind::Vertex => "Point",
            ShapeKind::Distance => "Distance",
            ShapeKind::Protractor => "Angle",
        },
        _ => "Text",
    }
}

fn count(number: usize, word: &str) -> String {
    if number == 1 { format!("1 {word}") } else { format!("{number} {word}s") }
}
