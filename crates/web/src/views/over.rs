use dioxus::prelude::*;
use editor::{Form, Role, Sketch, Viewing};
use viewport::Area;

use super::canvas::Canvas;
use crate::app::use_app;

/// Everything flat that lies over the views: the handles, the rectangle that is drawn, and how far something moved.
#[component]
pub fn Over() -> Element {
    let app = use_app();
    let canvas = use_context::<Canvas>();
    let sketches = use_memo(move || {
        let (editor, viewing) = (app.editor.read(), app.viewing.read());
        let Viewing { handling, .. } = &*viewing;
        let frames = viewing.frames(*canvas.room.read()).into_iter();
        let sketches = frames.map(|(eye, frame)| {
            let handles = viewing.handles(&editor, eye, frame);
            let area = frame.area;
            // Nothing else follows the pointer, so it only counts here.
            let follows = viewing.adding.is_some() || viewing.eyes[eye].display.rulers;
            let pointer = follows.then(|| *canvas.pointer.read()).flatten().filter(|[x, y]| area.contains(*x, *y));
            let pointer = pointer.map(|[x, y]| [x - area.x, y - area.y]);
            let hint = canvas.hint.read();
            let hint = hint.as_ref().filter(|(at, _)| *at == eye).map(|(_, hint)| hint.sketches(&frame));
            let mut sketches = hint.unwrap_or_default();
            sketches.extend(viewing.letters(&editor, eye, frame, pointer));
            sketches.extend(handles.into_iter().flat_map(|handles| handles.sketches(handling.touched, handling.axes)));
            (area, sketches)
        });
        sketches.collect::<Vec<_>>()
    });
    let deed = canvas.deed.read();
    rsx! {
        for (at, (area, sketches)) in sketches.read().iter().enumerate() {
            if !sketches.is_empty() {
                Sketches { key: "{at}", area: *area, sketches: sketches.clone() }
            }
        }
        if let Some(Area { x, y, width, height }) = deed.band {
            i { class: "band", style: "left: {x}px; top: {y}px; width: {width}px; height: {height}px" }
        }
        if let Some((words, [x, y])) = &deed.motion {
            output { class: "motion", style: "left: {x}px; top: {y}px", "{words}" }
        }
    }
}

/// Draws flat things in the place of a view.
#[component]
fn Sketches(area: Area, sketches: Vec<Sketch>) -> Element {
    let Area { x, y, width, height } = area;
    rsx! {
        svg { class: "sketches", "aria-hidden": "true", style: "left: {x}px; top: {y}px; width: {width}px; height: {height}px",
            for (at, Sketch { form, role }) in sketches.into_iter().enumerate() {
                match form {
                    Form::Line { points, width } => rsx! {
                        polyline { key: "{at}", class: "line {class(role)}", points: "{list(&points)}", stroke_width: "{width}" }
                    },
                    Form::Area(points) => rsx! {
                        polygon { key: "{at}", class: "area {class(role)}", points: "{list(&points)}" }
                    },
                    Form::Dot { at: [x, y], radius } => rsx! {
                        circle { key: "{at}", class: "area {class(role)}", cx: "{x:.1}", cy: "{y:.1}", r: "{radius}" }
                    },
                    Form::Words { at: [x, y], words } => rsx! {
                        text { key: "{at}", class: "area {class(role)}", x: "{x:.1}", y: "{y:.1}", "{words}" }
                    },
                }
            }
        }
    }
}

const fn class(role: Role) -> &'static str {
    match role {
        Role::Axis(0) => "x",
        Role::Axis(1) => "y",
        Role::Axis(_) => "z",
        Role::Ink => "ink",
        Role::Quiet => "quiet",
        Role::Held => "held",
        Role::OnColour => "on-colour",
    }
}

fn list(points: &[[f64; 2]]) -> String {
    points.iter().map(|[x, y]| format!("{x:.1},{y:.1}")).collect::<Vec<_>>().join(" ")
}
