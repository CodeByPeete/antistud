use dioxus::prelude::*;

use super::menus::{arrangement, command};
use crate::app::{use_app, use_viewing};
use crate::controls::Icon;
use crate::popover::{Menu, MenuButton};

/// A button that lets the hand do what a command chooses. It isn't chosen as long as something is added.
#[component]
fn Choice(id: &'static str, icon: &'static str, onpress: EventHandler<(Modifiers, bool)>) -> Element {
    let command = command(id);
    let on = use_viewing(move |viewing| {
        viewing.adding.is_none() && command.is_some_and(|command| command.is_on(viewing) == Some(true))
    })();
    let title = command.map(|command| command.title);
    rsx! {
        button {
            class: if on { "on" },
            title,
            aria_label: title,
            aria_pressed: on,
            onclick: move |event| onpress.call((event.modifiers(), on)),
            Icon { name: icon }
        }
    }
}

/// The tools for the hand.
#[component]
pub fn Dock() -> Element {
    let app = use_app();
    let (is_adding, shift) = use_viewing(|viewing| (viewing.adding.is_some(), viewing.snap.steps().shift))();
    let aims = [("aim-points", "point"), ("aim-edges", "line"), ("aim-faces", "face"), ("aim-subparts", "subpart")];
    let acts = [("act-move", "move"), ("act-rotate", "rotate"), ("act-scale", "scale")];
    rsx! {
        div { class: "dock", role: "toolbar", aria_label: "Tools for the hand",
            for (id, icon) in aims {
                Choice {
                    key: "{id}",
                    id,
                    icon,
                    onpress: move |(keys, _): (Modifiers, _)| {
                        app.run(id);
                        if keys.alt() {
                            let keeps = keys.ctrl() || keys.meta();
                            app.run_at_once("deselect-kind", &[("keeps_subparts".to_owned(), keeps.to_string())].into());
                        }
                    },
                }
            }
            MenuButton { menu: Menu::Select, icon: "more" }
            i { class: "separator" }
            for (id, icon) in acts {
                // A second press leaves only the selecting.
                Choice { key: "{id}", id, icon, onpress: move |(_, is_on)| app.run(if is_on { "act-select" } else { id }) }
            }
            MenuButton { menu: Menu::Handles, icon: "more" }
            i { class: "separator" }
            MenuButton { menu: Menu::Add, icon: "plus", text: "Add", optional: true, on: is_adding }
            MenuButton { menu: Menu::Snap, icon: "snap", text: "{shift}" }
        }
    }
}

/// How the page is arranged and what the views show.
#[component]
pub fn ViewTools() -> Element {
    let icon = use_viewing(|viewing| {
        let alike = match viewing.eyes.len() {
            1 => "view-1",
            2 => "view-2",
            _ => "view-4",
        };
        arrangement(viewing).unwrap_or(alike)
    });
    rsx! {
        div { class: "view-tools",
            MenuButton { menu: Menu::Layout, icon: icon(), text: "Layout", optional: true }
            MenuButton { menu: Menu::Display, icon: "eye", text: "Display", optional: true }
        }
    }
}
