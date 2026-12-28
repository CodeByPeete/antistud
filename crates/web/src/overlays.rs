//! What lies over the page for a while.

mod about;
mod colours;
mod dialog;
mod form;
mod keys;
mod menu;
mod recent;
mod search;
mod settings;

use dioxus::prelude::*;
use editor::Screen;

use crate::app::{Overlay, use_app};
use crate::popover::OpenPopover;

use dialog::{Dialog, Modal};

pub use recent::RecentFiles;
pub use settings::Choose;

/// The last message, as long as nothing lies over the page that would hide it.
#[component]
pub fn Notice() -> Element {
    let app = use_app();
    let is_hidden = app.overlay.read().as_ref().is_some_and(|overlay| overlay.menu().is_none());
    if is_hidden {
        rsx! {}
    } else {
        rsx! { LastMessage {} }
    }
}

/// The last message, for a moment.
#[component]
fn LastMessage() -> Element {
    let mut app = use_app();
    let message = app.message.read();
    let Some(message) = message.as_ref() else { return rsx! {} };
    rsx! {
        // The browser ends it by itself: a message that nobody touches fades and is taken away.
        div {
            key: "{message.at}",
            class: "toast",
            // It goes on where it was when something comes over the page or goes.
            style: "animation-delay: {message.at - js_sys::Date::now()}ms",
            role: "status",
            onanimationend: move |event| {
                if event.animation_name() == "stay" {
                    app.message.set(None);
                }
            },
            span { "{message.text}" }
            if let Some((command, words)) = message.offer.filter(|_| app.editor.read().now() == message.when) {
                button { onclick: move |_| app.run(command), "{words}" }
            }
        }
    }
}

/// Whatever lies over the page now.
#[component]
pub fn Over() -> Element {
    let app = use_app();
    let overlay = app.overlay.read().clone();
    match overlay {
        None => rsx! {},
        Some(Overlay::Search) => rsx! { search::Search {} },
        Some(Overlay::Popover(popover)) => rsx! { OpenPopover { popover } },
        Some(Overlay::Menu) => rsx! { menu::Menu {} },
        Some(Overlay::Question(question)) => rsx! { dialog::Ask { question } },
        Some(Overlay::Form(command, reply)) => rsx! { form::Form { key: "{command.id}", command, reply } },
        Some(Overlay::Setting(id)) => rsx! { settings::OneSetting { id } },
        Some(Overlay::Text(title, name)) => rsx! { about::LibraryText { title, name } },
        Some(Overlay::Screen(screen)) => match screen {
            Screen::Settings => rsx! { settings::AllSettings {} },
            Screen::Keys => rsx! { keys::Keys {} },
            Screen::Help => rsx! { about::Help {} },
            Screen::About => rsx! { about::About {} },
            Screen::Messages => rsx! { about::Messages {} },
            Screen::Recent => rsx! { recent::Projects {} },
            Screen::Colours => rsx! { colours::ColourTable {} },
        },
    }
}
