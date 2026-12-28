use dioxus::prelude::*;
use editor::selected;

use super::canvas::Canvas;
use crate::app::{use_app, use_viewing};

/// Where the pointer is, and what else is worth to know.
#[component]
pub fn Status() -> Element {
    let app = use_app();
    let canvas = use_context::<Canvas>();
    let unit = use_viewing(|viewing| viewing.unit);
    let selected = use_memo(move || app.editor.read().part().and_then(selected));
    let status = use_memo(move || {
        let (editor, viewing) = (app.editor.read(), app.viewing.read());
        let pointer = *canvas.pointer.read();
        let frames = viewing.frames(*canvas.room.read());
        let under = frames.iter().find(|(_, frame)| pointer.is_some_and(|[x, y]| frame.area.contains(x, y)));
        let frame = under.or_else(|| frames.iter().find(|(eye, _)| *eye == viewing.active)).map(|(_, frame)| frame);
        let inside = under.zip(pointer).map(|((_, frame), [x, y])| [x - frame.area.x, y - frame.area.y]);
        editor::Status::new(&editor, &viewing, selected(), frame, inside.filter(|_| editor.part().is_some()))
    });
    let status = status.read();
    let place = status.place.as_ref();
    rsx! {
        div { class: if place.is_some() { "status" } else { "status idle" },
            span { class: "position",
                for (at, axis) in ["X", "Y", "Z"].into_iter().enumerate() {
                    i { class: "axis {axis.to_lowercase()}", "{axis}" }
                    b { {place.map_or("–", |place| &place[at])} }
                }
            }
            button { title: "Change the unit", onclick: move |_| app.run("next-unit"), "{unit().name()}" }
            span { class: "notes", role: "status", {status.notes.join(" · ")} }
        }
        if !status.guide.is_empty() {
            p { class: "guide", role: "status", {status.guide.join(" · ")} }
        }
    }
}
