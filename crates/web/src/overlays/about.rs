use dioxus::prelude::*;
use editor::{Screen, Shelf, commands};

use super::Dialog;
use crate::app::{Overlay, use_app};
use crate::controls::Row;
use crate::settings::read_text;

/// What this program is, who made it and what it is made of.
#[component]
pub fn About() -> Element {
    let mut app = use_app();
    let packs = read_text("packs").and_then(|list| serde_json::from_str::<Vec<Shelf>>(&list).ok()).unwrap_or_default();
    rsx! {
        Dialog { title: web_sys::window().and_then(|window| window.document()).map(|page| page.title()).unwrap_or_default(), onclose: move |()| app.overlay.set(None),
            div { class: "words",
                p { "Version {env!(\"CARGO_PKG_VERSION\")}. Makes and corrects parts for the LDraw library." }
                p {
                    "It is a rewrite of LDPartEditor by Nils Schmidt, which has the MIT licence. This program has the same licence: everyone may use, change and share it, if they keep the names and the licence. There is no warranty."
                }
                p {
                    "The parts library is by the LDraw community. Each file names its author and its licence, mostly CC BY 4.0. LDraw is a trademark of the Estate of James Jessiman, and LEGO one of the LEGO Group. Neither has to do with this program."
                }
                for pack in packs {
                    p { key: "{pack.folder}", class: "soft",
                        if pack.layer == ldraw::Layer::Official { "Released parts of " } else { "Unofficial parts of " }
                        "{pack.release}"
                    }
                }
            }
            for (name , title) in [("CAreadme.txt", "Licences of the parts"), ("CAlicense4.txt", "CC BY 4.0"), ("CAlicense.txt", "CC BY 2.0")] {
                Row {
                    key: "{name}",
                    icon: "text",
                    text: title,
                    onclick: move |()| app.overlay.set(Some(Overlay::Text(title, name))),
                }
            }
            Row { icon: "problem", text: "What went wrong", onclick: move |()| app.overlay.set(Some(Overlay::Screen(Screen::Messages))) }
        }
    }
}

/// A text of the library.
#[component]
pub fn LibraryText(title: &'static str, name: &'static str) -> Element {
    let mut app = use_app();
    let text = use_resource(move || async move {
        let shelves = app.shelves.peek().clone();
        match shelves.read(&ldraw::FileKey::new(ldraw::Layer::Official, name)).await {
            Ok(text) => String::from_utf8_lossy(&text).into_owned(),
            Err(error) => error.to_string(),
        }
    });
    rsx! {
        Dialog { title, is_wide: true, onclose: move |()| app.overlay.set(None),
            pre { class: "words", tabindex: "0", {text.read().clone().unwrap_or_default()} }
        }
    }
}

/// What went wrong, the newest first.
#[component]
pub fn Messages() -> Element {
    let mut app = use_app();
    let failures = app.failures.read();
    rsx! {
        Dialog { title: "What went wrong", onclose: move |()| app.overlay.set(None),
            div { class: "words",
                if failures.is_empty() {
                    p { "Nothing until now." }
                }
                for (at , text) in failures.iter().enumerate().rev() {
                    p { key: "{at}", "{text}" }
                }
            }
            if !failures.is_empty() {
                footer {
                    button { class: "push", onclick: move |_| app.failures.write().clear(), "Forget all" }
                }
            }
        }
    }
}

/// A heading, commands, and keys with what they do.
type Cheats = (&'static str, &'static [&'static str], &'static [(&'static str, &'static str)]);

/// What most people need first.
const CHEATS: &[Cheats] = &[
    ("Files", &["new", "open", "save", "save-as", "close", "next-part"], &[("Ctrl K", "Find everything")]),
    ("Changing", &["undo", "redo", "copy", "cut", "paste", "delete", "duplicate"], &[]),
    (
        "In the view",
        &[],
        &[
            ("Drag", "Turn"),
            ("Shift drag", "Move the view"),
            ("Wheel", "Nearer or farther"),
            ("Click", "Select"),
            ("Ctrl click", "Select more"),
            ("Drag what is selected", "Move it"),
        ],
    ),
    ("Selecting", &["points", "lines", "faces", "subparts", "select-all", "select-none"], &[]),
];

/// The most important keys on one page.
#[component]
pub fn Help() -> Element {
    let mut app = use_app();
    let settings = app.settings.read();
    let keys_of = |id: &&str| {
        let command = commands().find(|command| command.id == *id)?;
        Some((settings.keys(&command).first()?.replace('+', " "), command.title))
    };
    rsx! {
        Dialog { title: "The most important keys", is_wide: true, onclose: move |()| app.overlay.set(None),
            div { class: "two cheats",
                for (title , ids , others) in CHEATS {
                    section { key: "{title}",
                        h3 { "{title}" }
                        for (keys , what) in ids.iter().filter_map(keys_of).chain(others.iter().map(|(keys, what)| ((*keys).to_owned(), *what))) {
                            div { key: "{what}", class: "row", span { "{what}" } kbd { "{keys}" } }
                        }
                    }
                }
            }
            footer {
                button { class: "push", onclick: move |_| app.overlay.set(Some(Overlay::Screen(Screen::Keys))), "All keys" }
                button {
                    class: "push",
                    onclick: move |_| {
                        if let Some(window) = web_sys::window() {
                            // Only a page without a window can't print.
                            let _ = window.print();
                        }
                    },
                    "Print or save as PDF"
                }
            }
        }
    }
}
