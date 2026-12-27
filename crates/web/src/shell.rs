use dioxus::prelude::*;
use editor::{Editor, PartId};
use wasm_bindgen::prelude::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;
use web_sys::{DragEvent as Drop, Event as Leave, KeyboardEvent as Press};

use crate::app::{App, Overlay, use_viewing};
use crate::controls::{Icon, IconButton, Tabs};
use crate::overlays::{Notice, Search};
use crate::panels::{Colours, Parts, SelectionPanel, Tools};
use crate::text::TextPlace;
use crate::views::Views;
use crate::{folder, library, settings, work};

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

/// Hears every key as long as the page is there, wherever the focus is, and takes files that are dropped on it.
fn listen(app: App) {
    let Some(window) = web_sys::window() else { return };
    let hear = |name: &str, heard: JsValue| {
        // It only fails for things that are no functions.
        let _ = window.add_event_listener_with_callback(name, heard.unchecked_ref());
    };
    hear("keydown", Closure::<dyn Fn(Press)>::new(move |event| press(app, &event)).into_js_value());
    hear(
        "dragover",
        Closure::<dyn Fn(Drop)>::new(|event: Drop| {
            if event.data_transfer().is_some_and(|data| data.types().includes(&"Files".into(), 0)) {
                event.prevent_default();
            }
        })
        .into_js_value(),
    );
    hear(
        "drop",
        Closure::<dyn Fn(Drop)>::new(move |event: Drop| {
            if let Some(dropped) = event.data_transfer().and_then(|data| folder::part_in(&data)) {
                event.prevent_default();
                spawn_local(folder::open_dropped(app, &dropped));
            }
        })
        .into_js_value(),
    );
    // The browser asks whether to leave.
    hear(
        "beforeunload",
        Closure::<dyn Fn(Leave)>::new(move |event: Leave| {
            if app.editor.peek().parts().iter().any(|part| part.is_changed()) {
                event.prevent_default();
            }
        })
        .into_js_value(),
    );
}

/// Keys that every place to type in has a use for.
const KEYS_FOR_TYPING: [&str; 4] = ["Ctrl+A", "Ctrl+C", "Ctrl+V", "Ctrl+X"];

/// The name of the pressed keys, as [`editor::Command::keys`] has it.
pub fn keys_of(event: &Press) -> String {
    let mut keys = String::new();
    let control = event.ctrl_key() || event.meta_key();
    for (is_held, name) in [(control, "Ctrl+"), (event.alt_key(), "Alt+"), (event.shift_key(), "Shift+")] {
        if is_held {
            keys.push_str(name);
        }
    }
    let key = event.key();
    let is_letter = key.chars().count() == 1;
    keys + &if is_letter { key.to_uppercase() } else { key }
}

/// Runs the command that belongs to the pressed keys, if there is one.
fn press(mut app: App, event: &Press) {
    if app.overlay.peek().is_some() || event.default_prevented() {
        return;
    }
    let keys = keys_of(event);
    if keys == "Ctrl+K" {
        event.prevent_default();
        app.overlay.set(Some(Overlay::Search));
        return;
    }
    let is_typing = web_sys::window()
        .and_then(|window| window.document()?.active_element())
        .is_some_and(|element| element.matches("input, textarea, select, [contenteditable=true]").unwrap_or(false));
    if is_typing && (!keys.starts_with("Ctrl+") || KEYS_FOR_TYPING.contains(&&*keys)) {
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
    let held = use_signal(|| None);
    rsx! {
        header { class: "top",
            IconButton { icon: "panel-left", label: "Left side", onclick: move |()| app.run("left-side") }
            div { class: "open-parts", role: "tablist",
                for part in editor.parts() {
                    OpenPart {
                        key: "{part.id():?}",
                        id: part.id(),
                        name: part.name().to_owned(),
                        is_shown: Some(part.id()) == shown,
                        is_changed: part.is_changed(),
                        held,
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

/// An open part in the row of parts. It can be dragged to another place there.
#[component]
fn OpenPart(id: PartId, name: String, is_shown: bool, is_changed: bool, held: Signal<Option<PartId>>) -> Element {
    let mut app = crate::app::use_app();
    let mut close = move || {
        app.editor.write().show(id);
        app.run("close");
    };
    rsx! {
        div {
            class: if is_shown { "open-part on" } else { "open-part" },
            draggable: true,
            ondragstart: move |_| held.set(Some(id)),
            ondragend: move |_| held.set(None),
            ondragover: move |event| if held().is_some() { event.prevent_default() },
            ondrop: move |_| {
                if let Some(held) = held.take() {
                    app.editor.write().move_part(held, id);
                }
            },
            onauxclick: move |_| close(),
            button { role: "tab", aria_selected: is_shown, onclick: move |_| app.editor.write().show(id),
                "{name}"
                if is_changed {
                    i { class: "stud", title: "Not saved yet" }
                }
            }
            button { class: "close", aria_label: "Close {name}", title: "Close", onclick: move |_| close(),
                Icon { name: "close" }
            }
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
