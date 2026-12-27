use dioxus::prelude::*;
use editor::Command;
use ldraw::FileKey;

use crate::app::use_app;
use crate::controls::Icon;

/// The last message, for a moment.
#[component]
pub fn Notice() -> Element {
    let app = use_app();
    let message = app.message.read();
    let Some(message) = message.as_ref() else { return rsx! {} };
    rsx! {
        div { class: "toast on", role: "status",
            span { "{message.text}" }
            if message.can_undo {
                button { onclick: move |_| app.run("undo"), "Undo" }
            }
        }
    }
}

/// How many files of the library the search shows.
const MOST_FILES: usize = 30;

/// Something the search finds.
#[derive(Clone)]
enum Found {
    Command(Command),
    File(FileKey),
}

/// Finds every command by its new and its old name, and every file of the library.
#[component]
pub fn Search() -> Element {
    let mut app = use_app();
    let mut words = use_signal(String::new);
    let mut chosen = use_signal(|| 0_usize);
    let wanted = words.read().to_lowercase();
    let is_wanted = |command: &Command| {
        let names = std::iter::once(&command.title).chain(command.formerly);
        let names = names.copied().collect::<Vec<_>>().join(" ").to_lowercase();
        wanted.split_whitespace().all(|word| names.contains(word))
    };
    let editor = app.editor.read();
    let files = editor.library().files().filter(|file| !wanted.is_empty() && file.path.contains(&*wanted));
    let found: Vec<Found> = editor::commands()
        .filter(is_wanted)
        .map(Found::Command)
        .chain(files.take(MOST_FILES).cloned().map(Found::File))
        .collect();
    let mut run = move |found: &Found| {
        app.overlay.set(None);
        match found {
            Found::Command(command) => app.run(command.id),
            Found::File(file) => app.open_from_library(file.path.to_string()),
        }
    };
    let first = found.get(chosen()).cloned();
    let count = found.len();
    let press = move |event: KeyboardEvent| {
        event.stop_propagation();
        match event.key() {
            Key::Escape => app.overlay.set(None),
            Key::ArrowDown => chosen.set((chosen() + 1) % count.max(1)),
            Key::ArrowUp => chosen.set((chosen() + count.max(1) - 1) % count.max(1)),
            Key::Enter => {
                if let Some(found) = &first {
                    run(found);
                }
            }
            _ => return,
        }
        event.prevent_default();
    };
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
                    for (at, found) in found.into_iter().enumerate() {
                        {
                            let (icon, name, note) = match &found {
                                Found::Command(command) => (command.id, command.title, command.keys.first().copied()),
                                Found::File(file) => ("subpart", &*file.path, None),
                            };
                            let (name, note) = (name.to_owned(), note.unwrap_or_default());
                            rsx! {
                                button {
                                    key: "{icon} {name}",
                                    class: if at == chosen() { "row on" } else { "row" },
                                    onclick: move |_| run(&found),
                                    Icon { name: icon }
                                    span { "{name}" }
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
