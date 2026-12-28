use dioxus::prelude::*;
use editor::{Command, PREFERENCES, commands, fit};
use ldraw::{FileKey, Layer};
use web_sys::{ScrollIntoViewOptions, ScrollLogicalPosition};

use super::Modal;
use crate::app::{App, Overlay, soon, use_app};
use crate::controls::Row;
use crate::page;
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
    Command(Command),
    Setting(&'static str),
    File(FileKey),
}

/// What has all the words in its names, the best first, and files at the end. Without any words, only commands.
fn find(app: App, words: &str) -> Vec<Found> {
    let (editor, settings) = (app.editor.peek(), app.settings.peek());
    let fitting = |title: &str, formerly: &[&str]| fit(words, &[&[&*said(title), title][..], formerly].concat());
    let commands = commands().filter_map(|command| {
        let found = Found {
            goal: Goal::Command(command),
            icon: command.id,
            name: command.title.to_owned(),
            note: settings.keys(&command).first().copied().unwrap_or_default().to_owned(),
            is_ready: command.is_ready(&editor),
        };
        Some((fitting(command.title, command.formerly)?, found))
    });
    if words.trim().is_empty() {
        return commands.map(|(_, found)| found).collect();
    }
    let preferences = PREFERENCES.iter().filter_map(|known| {
        let found = Found {
            goal: Goal::Setting(known.field.id),
            icon: "settings",
            name: known.field.label.to_owned(),
            note: "Setting".into(),
            is_ready: true,
        };
        Some((fitting(known.field.label, &[known.formerly])?, found))
    });
    let mut named: Vec<_> = commands.chain(preferences).collect();
    named.sort_by_key(|(fit, _)| *fit);
    let files = editor.library().search(words).into_iter().take(MOST_FILES).map(|(file, title)| Found {
        goal: Goal::File(file.clone()),
        icon: "subpart",
        name: format!("{title}{}", if file.layer == Layer::Unofficial { ", unofficial" } else { "" }),
        note: file.path.rsplit('/').next().unwrap_or_default().to_owned(),
        is_ready: true,
    });
    named.into_iter().map(|(_, found)| found).chain(files).collect()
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
            Goal::Command(command) => app.run(*command),
            Goal::Setting(id) => app.overlay.set(Some(Overlay::Setting(id))),
            Goal::File(file) => soon(app.open_file(file.clone())),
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
            if found.read().is_empty() {
                p { role: "status", "Nothing found" }
            }
            div { class: "list",
                for (at , found) in found().into_iter().enumerate() {
                    Row {
                        key: "{found.goal:?}",
                        icon: found.icon,
                        text: found.name.clone(),
                        is_name: matches!(found.goal, Goal::File(_)),
                        note: found.note.clone(),
                        on: at == chosen(),
                        disabled: !found.is_ready,
                        onclick: move |()| run(&found),
                    }
                }
            }
        }
    }
}

/// Scrolls the list to the row that Enter would take.
fn show_chosen() {
    if let Some(row) = page::find::<web_sys::Element>(".commands .row.on") {
        let options = ScrollIntoViewOptions::new();
        options.set_block(ScrollLogicalPosition::Nearest);
        row.scroll_into_view_with_scroll_into_view_options(&options);
    }
}
