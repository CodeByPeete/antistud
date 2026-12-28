use dioxus::prelude::*;
use editor::{Act, Aim, TextSide, Viewing};
use viewport::{Layout, ViewCount};

use crate::app::{use_app, use_viewing};
use crate::controls::Icon;
use crate::popover::{Menu, MenuButton};

/// The tools for the hand.
#[component]
pub fn Dock() -> Element {
    let mut app = use_app();
    let chosen =
        use_viewing(|viewing| (viewing.aim, viewing.act, viewing.adding.is_some(), viewing.snap.steps().shift));
    let (aim, act, is_adding, shift) = chosen();
    let aims = [
        (Aim::Points, "point", "Select points"),
        (Aim::Edges, "line", "Select lines"),
        (Aim::Faces, "face", "Select faces"),
        (Aim::Subparts, "subpart", "Select subparts"),
    ];
    let acts = [(Act::Move, "move", "Move"), (Act::Rotate, "rotate", "Rotate"), (Act::Scale, "scale", "Scale")];
    let mut choose = move |change: &dyn Fn(&mut Viewing)| {
        app.viewing.with_mut(|viewing| {
            viewing.adding = None;
            change(viewing);
        });
    };
    rsx! {
        div { class: "dock", role: "toolbar", aria_label: "Tools for the hand",
            for (this, icon, name) in aims {
                button {
                    class: if aim == this && !is_adding { "on" },
                    title: name,
                    aria_label: name,
                    aria_pressed: aim == this,
                    onclick: move |event| {
                        choose(&|viewing| viewing.aim = this);
                        let keys = event.modifiers();
                        if keys.alt() {
                            let keeps = keys.ctrl() || keys.meta();
                            app.run_with("deselect-kind", &[("keeps_subparts".to_owned(), keeps.to_string())].into());
                        }
                    },
                    Icon { name: icon }
                }
            }
            MenuButton { menu: Menu::Select, icon: "more" }
            i { class: "separator" }
            for (this, icon, name) in acts {
                button {
                    class: if act == this && !is_adding { "on" },
                    title: name,
                    aria_label: name,
                    aria_pressed: act == this,
                    // A second press leaves only the selecting.
                    onclick: move |_| {
                        choose(&|viewing| viewing.act = if viewing.act == this { Act::Select } else { this });
                    },
                    Icon { name: icon }
                }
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
        let is = |count| viewing.layout == Layout::even(count);
        match viewing.places.text_side {
            TextSide::Left | TextSide::Right if is(ViewCount::Four) => "view-classic",
            _ if is(ViewCount::One) || viewing.eyes.len() == 1 => "view-1",
            _ if viewing.eyes.len() == 2 => "view-2",
            _ => "view-4",
        }
    });
    rsx! {
        div { class: "view-tools",
            MenuButton { menu: Menu::Layout, icon: icon(), text: "Layout", optional: true }
            MenuButton { menu: Menu::Display, icon: "eye", text: "Display", optional: true }
        }
    }
}
