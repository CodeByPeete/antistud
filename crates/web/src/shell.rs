use dioxus::prelude::*;
use editor::Editor;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use web_sys::KeyboardEvent as Press;

use crate::app::{App, Overlay, use_viewing};
use crate::controls::{Icon, IconButton, Tabs};
use crate::overlays::{Notice, Search};
use crate::panels::{Colours, Parts, SelectionPanel, Tools};
use crate::text::TextPlace;
use crate::views::Views;
use crate::{library, settings, work};

/// The whole page.
#[component]
pub fn Shell() -> Element {
    let app = App::provide();
    use_hook(|| {
        library::start(app);
        listen(app);
    });
    work::use_worker(app);
    settings::use_kept(app);
    let places = use_viewing(|viewing| viewing.places)();
    let class = [("app", true), ("no-left", !places.left), ("no-right", !places.right), ("no-text", !places.text)];
    let class = class.iter().filter(|(_, on)| *on).map(|(name, _)| *name).collect::<Vec<_>>().join(" ");
    rsx! {
        div { class,
            Top {}
            aside { class: "side left", LeftSide {} }
            main { class: "work", Views {} TextPlace {} }
            aside { class: "side right", RightSide {} }
            Notice {}
            if *app.overlay.read() == Some(Overlay::Search) {
                Search {}
            }
        }
    }
}

/// Hears every key as long as the page is there, wherever the focus is.
fn listen(app: App) {
    let hear = Closure::<dyn Fn(Press)>::new(move |event| press(app, &event)).into_js_value();
    if let Some(window) = web_sys::window() {
        // It only fails for things that are no functions.
        let _ = window.add_event_listener_with_callback("keydown", hear.unchecked_ref());
    }
}

/// Runs the command that belongs to the pressed keys, if there is one.
fn press(mut app: App, event: &Press) {
    if app.overlay.peek().is_some() || event.default_prevented() {
        return;
    }
    let control = event.ctrl_key() || event.meta_key();
    let mut keys = String::new();
    for (is_held, name) in [(control, "Ctrl+"), (event.alt_key(), "Alt+"), (event.shift_key(), "Shift+")] {
        if is_held {
            keys.push_str(name);
        }
    }
    let key = event.key();
    let is_letter = key.chars().count() == 1;
    keys.push_str(&if is_letter { key.to_uppercase() } else { key });
    if keys == "Ctrl+K" {
        event.prevent_default();
        app.overlay.set(Some(Overlay::Search));
        return;
    }
    let is_typing = web_sys::window()
        .and_then(|window| window.document()?.active_element())
        .is_some_and(|element| element.matches("input, select, [contenteditable=true]").unwrap_or(false));
    if is_typing && !control {
        return;
    }
    if let Some(command) = app.settings.peek().command(&keys) {
        event.prevent_default();
        app.run(command.id);
    }
}

#[component]
fn Top() -> Element {
    let mut app = crate::app::use_app();
    let editor = app.editor.read();
    let is_ready = |id: &str| editor::commands().any(|command| command.id == id && command.is_ready(&editor));
    let shown = editor.part().map(|part| part.id());
    rsx! {
        header { class: "top",
            IconButton { icon: "panel-left", label: "Left side", onclick: move |()| app.run("left-side") }
            div { class: "open-parts", role: "tablist",
                for part in editor.parts() {
                    button {
                        key: "{part.id():?}",
                        role: "tab",
                        class: if Some(part.id()) == shown { "open-part on" } else { "open-part" },
                        aria_selected: Some(part.id()) == shown,
                        onclick: { let id = part.id(); move |_| app.editor.write().show(id) },
                        "{part.name()}"
                        if part.is_changed() {
                            i { class: "stud", title: "Not saved yet" }
                        }
                    }
                }
            }
            button { class: "search-button", onclick: move |_| app.overlay.set(Some(Overlay::Search)),
                Icon { name: "search" }
                span { "Search" }
                kbd { "Ctrl K" }
            }
            for (id, title, keys) in [("undo", "Undo", "Ctrl+Z"), ("redo", "Redo", "Ctrl+Y")] {
                IconButton { icon: id, label: title, keys, disabled: !is_ready(id), onclick: move |()| app.run(id) }
            }
            IconButton { icon: "panel-right", label: "Right side", onclick: move |()| app.run("right-side") }
        }
    }
}

#[component]
fn LeftSide() -> Element {
    let mut chosen = use_signal(|| 0);
    rsx! {
        Tabs { label: "Take from", names: vec!["Parts".into(), "Colours".into()], chosen: chosen(), onchoose: move |at| chosen.set(at) }
        div { class: "panel",
            match chosen() {
                0 => rsx! { Parts {} },
                _ => rsx! { Colours {} },
            }
        }
    }
}

#[component]
fn RightSide() -> Element {
    let mut app = crate::app::use_app();
    let tools = use_viewing(|viewing| viewing.places.tools)();
    let choose = move |at| {
        app.viewing.with_mut(|viewing| viewing.places.tools = at == 1);
        if at == 0 {
            app.editor.with_mut(Editor::drop_tool);
        }
    };
    rsx! {
        Tabs { label: "Change", names: vec!["Selection".into(), "Tools".into()], chosen: usize::from(tools), onchoose: choose }
        div { class: "panel",
            if tools {
                Tools {}
            } else {
                SelectionPanel {}
            }
        }
    }
}
