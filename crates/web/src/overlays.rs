//! What lies over the page for a while.

mod about;
mod colours;
mod dialog;
mod form;
mod keys;
mod menu;
mod open;
mod recent;
mod search;
mod settings;

use dioxus::prelude::*;
use editor::Screen;

use crate::app::use_app;
use crate::popover::OpenPopover;

use dialog::{Dialog, Modal};

pub use open::{Overlay, Overlays, Question, Reply};
pub use recent::RecentFiles;
pub use settings::Choose;

/// The last message, for a moment, unless something lies over this place that would hide it.
#[component]
pub fn Notice() -> Element {
    let mut app = use_app();
    let is_hidden = match use_hook(try_consume_context::<Height>) {
        Some(Height(at)) => app.overlays.read().all().len() > at + 1,
        None => app.overlays.read().is_covering(),
    };
    if is_hidden {
        return rsx! {};
    }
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
    rsx! {
        for (at , overlay) in app.overlays.read().all().iter().cloned().enumerate() {
            One { key: "{at}", at, overlay }
        }
    }
}

/// Which of the things over the page something belongs to, from the lowest.
#[derive(Clone, Copy, PartialEq)]
struct Height(usize);

#[component]
fn One(at: usize, overlay: Overlay) -> Element {
    use_context_provider(|| Height(at));
    match overlay {
        Overlay::Search => rsx! { search::Search {} },
        Overlay::Popover(popover) => rsx! { OpenPopover { popover } },
        Overlay::Menu => rsx! { menu::Menu {} },
        Overlay::Question(question) => rsx! { dialog::Ask { question } },
        Overlay::Form(command, reply) => rsx! { form::Form { key: "{command.id}", command, reply } },
        Overlay::Setting(id) => rsx! { settings::OneSetting { id } },
        Overlay::Text(title, name) => rsx! { about::LibraryText { title, name } },
        Overlay::Screen(screen) => match screen {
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
