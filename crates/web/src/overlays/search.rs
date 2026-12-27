use std::sync::Arc;

use dioxus::prelude::*;
use editor::{Command, PREFERENCES, Preference};
use ldraw::{FileKey, Layer};
use wasm_bindgen_futures::spawn_local;

use crate::app::{Overlay, Same, use_app};
use crate::controls::Icon;
use crate::words::said;

/// How many files of the library the search shows.
const MOST_FILES: usize = 30;

/// Something the search finds.
#[derive(Clone)]
enum Found {
    Command(Command),
    Preference(&'static Preference),
    File(FileKey, String),
}

/// Finds every command and setting by its new and its old name, and every file by its number and title.
#[component]
pub fn Search() -> Element {
    let mut app = use_app();
    let mut words = use_signal(String::new);
    let mut chosen = use_signal(|| 0_usize);
    let found = use_memo(move || {
        let words = words.read();
        let wanted = words.to_lowercase();
        let is_wanted = |names: &str| {
            let names = names.to_lowercase();
            wanted.split_whitespace().all(|word| names.contains(word))
        };
        let commands = editor::commands().filter(|command| {
            is_wanted(&format!("{} {} {}", said(command.title), command.title, command.formerly.join(" ")))
        });
        let mut commands: Vec<Command> = commands.collect();
        // What was typed as it is called comes before what only has the same words.
        commands.sort_by_key(|command| !said(command.title).to_lowercase().starts_with(&wanted));
        let mut found: Vec<Found> = commands.into_iter().map(Found::Command).collect();
        if !wanted.trim().is_empty() {
            let preferences = PREFERENCES.iter();
            let preferences = preferences.filter(|known| {
                let label = known.field.label;
                is_wanted(&format!("{} {label} {}", said(label), known.formerly))
            });
            found.extend(preferences.map(Found::Preference));
            let editor = app.editor.peek();
            let files = editor.library().search(&words);
            let files = files.into_iter().take(MOST_FILES);
            found.extend(files.map(|(file, title)| Found::File(file.clone(), title.to_owned())));
        }
        Same(Arc::new(found))
    });
    let is_ready = move |found: &Found| match found {
        Found::Command(command) => command.is_ready(&app.editor.peek()),
        Found::Preference(_) | Found::File(..) => true,
    };
    let mut run = move |found: &Found| {
        if !is_ready(found) {
            return;
        }
        app.overlay.set(None);
        match found {
            Found::Command(command) => app.run(command.id),
            Found::Preference(preference) => app.overlay.set(Some(Overlay::Setting(preference.field.id))),
            Found::File(file, _) => spawn_local(app.open_file(file.clone())),
        }
    };
    let press = move |event: KeyboardEvent| {
        event.stop_propagation();
        let found = &found.read().0;
        let count = found.len().max(1);
        match event.key() {
            Key::Escape => app.overlay.set(None),
            Key::ArrowDown => chosen.set((chosen() + 1) % count),
            Key::ArrowUp => chosen.set((chosen() + count - 1) % count),
            Key::Enter => {
                if let Some(found) = found.get(chosen()) {
                    run(found);
                }
            }
            _ => return,
        }
        event.prevent_default();
    };
    let settings = app.settings.read();
    rsx! {
        div { class: "palette on", onclick: move |_| app.overlay.set(None),
            div { class: "palette-box", role: "dialog", aria_label: "Search", onclick: |event| event.stop_propagation(),
                input {
                    placeholder: "What do you want to do?",
                    aria_label: "Search",
                    value: "{words}",
                    onmounted: move |event| async move { drop(event.set_focus(true).await) },
                    oninput: move |event| {
                        words.set(event.value());
                        chosen.set(0);
                    },
                    onkeydown: press,
                }
                div { class: "list",
                    for (at, found) in found.read().0.iter().cloned().enumerate() {
                        {
                            let is_file = matches!(found, Found::File(..));
                            let (key, icon, name, note) = match &found {
                                Found::Command(command) => {
                                    let keys = settings.keys(command).first().copied().unwrap_or_default().to_owned();
                                    (command.id.to_owned(), command.id, command.title.to_owned(), keys)
                                }
                                Found::Preference(preference) => {
                                    let field = preference.field;
                                    (format!("setting {}", field.id), "settings", field.label.to_owned(), "Setting".into())
                                }
                                Found::File(file, title) => {
                                    let place = match file.layer {
                                        Layer::Beside | Layer::Project => "",
                                        Layer::Unofficial => ", unofficial",
                                        Layer::Official => "",
                                    };
                                    let name = file.path.rsplit('/').next().unwrap_or_default();
                                    (format!("{file:?}"), "subpart", format!("{title}{place}"), name.to_owned())
                                }
                            };
                            rsx! {
                                button {
                                    key: "{key}",
                                    class: if at == chosen() { "row on" } else { "row" },
                                    disabled: !is_ready(&found),
                                    onclick: move |_| run(&found),
                                    Icon { name: icon }
                                    span { translate: is_file.then_some("no"), "{name}" }
                                    small { "{note}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
