use dioxus::prelude::*;
use editor::{PREFERENCES, Preference, Screen, Section, commands};

use super::Dialog;
use crate::app::{App, Overlay, use_app};
use crate::controls::Row;
use crate::panels::Setting;

/// What else has to do with settings, by heading.
const MORE: &[(&str, &[&str])] = &[
    (
        "Where files are",
        &[
            "open-project",
            "new-project",
            "rename-project",
            "project-folder",
            "official-folder",
            "unofficial-folder",
            "usual-libraries",
            "keep-library",
            "choose-colours",
            "usual-colours",
        ],
    ),
    ("All settings", &["keys", "save-settings", "load-settings", "reset-settings"]),
];

/// One preference that can be changed. It counts at once.
#[component]
pub fn Choose(id: &'static str) -> Element {
    let mut app: App = use_app();
    let Ok(preference) = Preference::named(id) else { return rsx! {} };
    let value = preference.read(&app.settings.read());
    rsx! {
        Setting {
            field: preference.field,
            value,
            onchange: move |value: String| {
                let result = preference.write(&mut app.settings.write(), &value);
                if let Err(wrong) = result {
                    app.say(wrong.to_string());
                }
            },
        }
        if !preference.field.help.is_empty() {
            p { class: "note soft", "{preference.field.help}" }
        }
    }
}

/// All settings.
#[component]
pub fn AllSettings() -> Element {
    let mut app = use_app();
    let project = app.settings.read().project.clone();
    rsx! {
        Dialog { title: "Settings", is_wide: true, onclose: move |()| app.overlay.set(None),
            div { class: "two",
                for section in Section::ALL {
                    section { key: "{section.title()}",
                        h3 { "{section.title()}" }
                        for preference in PREFERENCES.iter().filter(|preference| preference.section == section) {
                            Choose { key: "{preference.field.id}", id: preference.field.id }
                        }
                    }
                }
                for (title , items) in MORE {
                    section { key: "{title}",
                        h3 { "{title}" }
                        if *title == "Where files are" {
                            p { class: "note", "This is the project {project}." }
                        }
                        for command in items.iter().filter_map(|id| commands().find(|known| known.id == *id)) {
                            Row {
                                key: "{command.id}",
                                icon: command.id,
                                text: command.title,
                                onclick: move |()| {
                                    app.overlay.set(None);
                                    app.run(command.id);
                                },
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One setting alone, as the search finds it.
#[component]
pub fn OneSetting(id: &'static str) -> Element {
    let mut app = use_app();
    rsx! {
        Dialog { title: "Setting", onclose: move |()| app.overlay.set(None),
            Choose { id }
            footer {
                button {
                    class: "push",
                    onclick: move |_| app.overlay.set(Some(Overlay::Screen(Screen::Settings))),
                    "All settings"
                }
            }
        }
    }
}
