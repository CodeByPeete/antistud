use dioxus::prelude::*;
use editor::Home;
use ldraw::Layer;
use wasm_bindgen_futures::spawn_local;

use super::Dialog;
use crate::app::use_app;
use crate::controls::{Icon, Row};

/// The files that were open before.
#[component]
pub fn RecentFiles(#[props(default = usize::MAX)] most: usize) -> Element {
    let mut app = use_app();
    let settings = app.settings.read();
    let files = settings.recent_files().take(most).map(|(project, home)| (project.clone(), home.clone()));
    rsx! {
        for (project , home) in files.collect::<Vec<(String, Home)>>() {
            button {
                key: "{project} {home:?}",
                class: "row",
                title: "{home.path}",
                onclick: {
                    let (project, home) = (project.clone(), home.clone());
                    move |_| {
                        app.overlay.set(None);
                        spawn_local(app.open_again(project.clone(), home.clone()));
                    }
                },
                Icon { name: "file" }
                span { translate: "no", "{home.name()}" }
                match home.layer {
                    Layer::Beside => rsx! { small { "On this device" } },
                    Layer::Project => rsx! { small { translate: "no", "{project}" } },
                    Layer::Unofficial => rsx! { small { "Unofficial" } },
                    Layer::Official => rsx! { small { "Official" } },
                }
            }
        }
    }
}

/// All projects, and what was open before.
#[component]
pub fn Projects() -> Element {
    let mut app = use_app();
    let projects = use_resource(move || app.projects());
    let has_files = app.settings.read().recent_files().next().is_some();
    let begin = move |()| {
        app.overlay.set(None);
        app.run("new-project");
    };
    rsx! {
        Dialog { title: "Open again",
            div { class: "list",
                h3 { "Projects" }
                for name in projects.read().clone().unwrap_or_default() {
                    button {
                        key: "{name}",
                        class: "row",
                        onclick: {
                            let name = name.clone();
                            move |_| {
                                app.overlay.set(None);
                                spawn_local(app.switch_project(name.clone()));
                            }
                        },
                        Icon { name: "folder" }
                        span { translate: "no", "{name}" }
                        if name == app.editor.read().project {
                            small { "open" }
                        }
                    }
                }
                Row { icon: "plus", text: "New project", onclick: begin }
                if has_files {
                    h3 { "Files" }
                }
                RecentFiles {}
            }
        }
    }
}
