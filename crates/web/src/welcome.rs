use dioxus::prelude::*;
use editor::{Recent, Screen};
use wasm_bindgen_futures::spawn_local;

use crate::app::{Overlay, use_app};
use crate::controls::Row;
use crate::overlays::Choose;

/// So many of the last files are offered.
const FEW: usize = 5;

/// What to begin with while no part is open: the questions for the first time, a new part, and what was open before.
#[component]
pub fn Welcome() -> Element {
    let mut app = use_app();
    let settings = app.settings.read();
    let files = settings.recent.iter().filter_map(|recent| match recent {
        Recent::File(project, home) => Some((project.clone(), home.clone())),
        Recent::Project(_) => None,
    });
    let files: Vec<_> = files.take(FEW).collect();
    let is_named = !settings.author.name.trim().is_empty();
    rsx! {
        div { class: "welcome",
            if settings.is_set_up {
                h3 { class: "title", "Begin with a part" }
            } else {
                h3 { class: "title", "Who makes the parts?" }
                p { class: "note", "It goes into the header of every new part, and nowhere else." }
                for id in ["name", "user", "licence"] {
                    Choose { key: "{id}", id }
                }
                p { class: "note", role: "status",
                    if is_named { "The settings have the folders and everything else." } else { "Your real name is missing. The parts library needs it." }
                }
                footer {
                    button {
                        class: "apply",
                        disabled: !is_named,
                        onclick: move |_| app.settings.write().is_set_up = true,
                        "Start"
                    }
                    button { class: "push", onclick: move |_| app.settings.write().is_set_up = true, "Later" }
                }
            }
            Row { icon: "new", text: "New part", onclick: move |()| app.run("new") }
            Row { icon: "open", text: "Open a file", onclick: move |()| app.run("open") }
            Row { icon: "import", text: "Settings of LDPartEditor", onclick: move |()| app.run("load-settings") }
            if !files.is_empty() {
                h3 { "Open again" }
            }
            for (project , home) in files {
                Row {
                    key: "{project} {home:?}",
                    icon: "file",
                    text: home.name(),
                    note: project.clone(),
                    onclick: move |()| spawn_local(app.open_recent(project.clone(), home.clone())),
                }
            }
            if !settings.recent.is_empty() {
                Row { icon: "recent", text: "All projects and files", onclick: move |()| app.overlay.set(Some(Overlay::Screen(Screen::Recent))) }
            }
        }
    }
}
