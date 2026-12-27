use dioxus::prelude::*;
use editor::{Home, Recent};
use ldraw::Layer;
use wasm_bindgen_futures::spawn_local;

use super::Dialog;
use crate::app::use_app;
use crate::controls::{Icon, Row};

/// All projects, and what was open before.
#[component]
pub fn Projects() -> Element {
    let mut app = use_app();
    let projects = use_resource(move || app.projects());
    let settings = app.settings.read();
    let files: Vec<(String, Home)> = settings
        .recent
        .iter()
        .filter_map(|recent| match recent {
            Recent::File(project, home) => Some((project.clone(), home.clone())),
            Recent::Project(_) => None,
        })
        .collect();
    let mut close = move || app.overlay.set(None);
    rsx! {
        Dialog { title: "Open again", onclose: move |()| close(),
            div { class: "list",
                h3 { "Projects" }
                for name in projects.read().clone().unwrap_or_default() {
                    Row {
                        key: "{name}",
                        icon: "folder",
                        text: name.clone(),
                        note: if name == settings.project { "open" } else { "" },
                        onclick: {
                            let mut close = close;
                            move |()| {
                                close();
                                spawn_local(app.switch_project(name.clone()));
                            }
                        },
                    }
                }
                Row { icon: "plus", text: "New project", onclick: { let mut close = close; move |()| { close(); app.run("new-project"); } } }
                if !files.is_empty() {
                    h3 { "Files" }
                }
                for (project , home) in files {
                    button {
                        key: "{project} {home.path} {home.layer:?}",
                        class: "row",
                        title: "{home.path}",
                        onclick: {
                            let mut close = close;
                            let (project, home) = (project.clone(), home.clone());
                            move |_| {
                                close();
                                spawn_local(app.open_recent(project.clone(), home.clone()));
                            }
                        },
                        Icon { name: "file" }
                        span { translate: "no", "{home.name()}" }
                        small {
                            match home.layer {
                                Layer::Beside => "On this device".to_owned(),
                                Layer::Project => project.clone(),
                                Layer::Unofficial => "Unofficial".to_owned(),
                                Layer::Official => "Official".to_owned(),
                            }
                        }
                    }
                }
            }
        }
    }
}
