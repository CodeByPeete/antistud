use dioxus::prelude::*;
use editor::{Command, PREFERENCES, commands};
use ldraw::{FileKey, Layer};
use wasm_bindgen_futures::spawn_local;
use web_sys::{ScrollIntoViewOptions, ScrollLogicalPosition};

use super::Modal;
use crate::app::{App, Overlay, use_app};
use crate::controls::Icon;
use crate::words::said;

/// How many files of the library the search shows.
const MOST_FILES: usize = 30;

/// Something the search finds.
#[derive(Clone, PartialEq)]
struct Found {
    goal: Goal,
    icon: &'static str,
    name: String,
    note: String,
    is_ready: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Goal {
    Command(&'static str),
    Setting(&'static str),
    File(FileKey),
}

/// What has all the words in one of its names. Without any words, only commands.
fn find(app: App, words: &str) -> Vec<Found> {
    let (editor, settings) = (app.editor.peek(), app.settings.peek());
    let words = words.to_lowercase();
    let is_wanted = |title: &str, others: &str| {
        let names = format!("{} {title} {others}", said(title)).to_lowercase();
        words.split_whitespace().all(|word| names.contains(word))
    };
    let is_wanted_command = |command: &Command| is_wanted(command.title, &command.formerly.join(" "));
    let mut commands: Vec<Command> = commands().filter(is_wanted_command).collect();
    // What is called just so comes first, then what begins with the words, and last what only has them.
    commands.sort_by_key(|command| {
        let title = said(command.title).to_lowercase();
        (title != words, !title.starts_with(&words))
    });
    let commands = commands.into_iter().map(|command| Found {
        goal: Goal::Command(command.id),
        icon: command.id,
        name: command.title.to_owned(),
        note: settings.keys(&command).first().copied().unwrap_or_default().to_owned(),
        is_ready: command.is_ready(&editor),
    });
    if words.trim().is_empty() {
        return commands.collect();
    }
    let preferences = PREFERENCES.iter().filter(|known| is_wanted(known.field.label, known.formerly));
    let preferences = preferences.map(|known| Found {
        goal: Goal::Setting(known.field.id),
        icon: "settings",
        name: known.field.label.to_owned(),
        note: "Setting".into(),
        is_ready: true,
    });
    let files = editor.library().search(&words).into_iter().take(MOST_FILES).map(|(file, title)| Found {
        goal: Goal::File(file.clone()),
        icon: "subpart",
        name: format!("{title}{}", if file.layer == Layer::Unofficial { ", unofficial" } else { "" }),
        note: file.path.rsplit('/').next().unwrap_or_default().to_owned(),
        is_ready: true,
    });
    commands.chain(preferences).chain(files).collect()
}

/// Finds every command and setting by its new and its old name, and every file by its number and title.
#[component]
pub fn Search() -> Element {
    let mut app = use_app();
    let mut words = use_signal(String::new);
    let mut chosen = use_signal(|| 0_usize);
    let found = use_memo(move || find(app, &words.read()));
    use_effect(move || {
        chosen.read();
        show_chosen();
    });
    let mut run = move |found: &Found| {
        if !found.is_ready {
            return;
        }
        app.overlay.set(None);
        match &found.goal {
            Goal::Command(id) => app.run(id),
            Goal::Setting(id) => app.overlay.set(Some(Overlay::Setting(id))),
            Goal::File(file) => spawn_local(app.open_file(file.clone())),
        }
    };
    let press = move |event: KeyboardEvent| {
        let found = found.read();
        let count = found.len().max(1);
        match event.key() {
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
    rsx! {
        Modal { class: "box commands", label: "Search", is_fleeting: true,
            input {
                placeholder: "What do you want to do?",
                aria_label: "Search",
                value: "{words}",
                oninput: move |event| {
                    words.set(event.value());
                    chosen.set(0);
                },
                onkeydown: press,
            }
            div { class: "list",
                for (at , found) in found().into_iter().enumerate() {
                    button {
                        key: "{found.goal:?}",
                        class: if at == chosen() { "row on" } else { "row" },
                        disabled: !found.is_ready,
                        onclick: { let found = found.clone(); move |_| run(&found) },
                        Icon { name: found.icon }
                        span { translate: matches!(found.goal, Goal::File(_)).then_some("no"), "{found.name}" }
                        small { "{found.note}" }
                    }
                }
            }
        }
    }
}

/// Scrolls the list to the row that Enter would take.
fn show_chosen() -> Option<()> {
    let row = web_sys::window()?.document()?.query_selector(".commands .row.on").ok()??;
    let options = ScrollIntoViewOptions::new();
    options.set_block(ScrollLogicalPosition::Nearest);
    row.scroll_into_view_with_scroll_into_view_options(&options);
    Some(())
}
