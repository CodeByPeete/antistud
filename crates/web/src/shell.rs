use dioxus::prelude::*;
use editor::{Editor, PartId};
use wasm_bindgen::JsCast;
use wasm_bindgen::convert::FromWasmAbi;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::{DragEvent as Drop, Event as Leave, HtmlElement, KeyboardEvent as Press};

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
    hear("keydown", move |event: Press| press(app, &event));
    // Without this, the browser would show a dropped file instead of the page.
    let has_files = |event: &Drop| event.data_transfer().filter(|data| data.types().includes(&"Files".into(), 0));
    hear("dragover", move |event: Drop| {
        has_files(&event).into_iter().for_each(|_| event.prevent_default());
    });
    hear("drop", move |event: Drop| {
        let Some(data) = has_files(&event) else { return };
        event.prevent_default();
        match folder::part_in(&data) {
            Some(dropped) => spawn_local(folder::open_dropped(app, &dropped)),
            None => app.say("Only .dat files can be opened"),
        }
    });
    // The browser asks whether to leave.
    hear("beforeunload", move |event: Leave| {
        let editor = app.editor.peek();
        if editor.can_reopen() || editor.parts().iter().any(|part| part.is_changed()) {
            event.prevent_default();
        }
    });
}

fn hear<E: FromWasmAbi + 'static>(name: &str, heard: impl Fn(E) + 'static) {
    if let Some(window) = web_sys::window() {
        let heard = Closure::<dyn Fn(E)>::new(heard).into_js_value();
        // It only fails for things that are no functions.
        let _ = window.add_event_listener_with_callback(name, heard.unchecked_ref());
    }
}

/// Keys that every place to type in has a use for.
const KEYS_FOR_TYPING: [&str; 4] = ["Ctrl+A", "Ctrl+C", "Ctrl+V", "Ctrl+X"];

/// The name of the pressed keys, as [`editor::Command::keys`] has it.
pub fn keys_of(event: &Press) -> String {
    let mut keys = String::new();
    let control = event.ctrl_key() || event.meta_key();
    let key = event.key();
    let is_letter = key.chars().count() == 1;
    // A sign that needs Shift says so itself.
    let shift = event.shift_key() && (!is_letter || key.chars().all(char::is_alphabetic));
    for (is_held, name) in [(control, "Ctrl+"), (event.alt_key(), "Alt+"), (shift, "Shift+")] {
        if is_held {
            keys.push_str(name);
        }
    }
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
    let field = web_sys::window()
        .and_then(|window| window.document()?.active_element())
        .filter(|element| element.matches("input, textarea, select, [contenteditable=true]").unwrap_or(false));
    if field.is_some() && (!keys.starts_with("Ctrl+") || KEYS_FOR_TYPING.contains(&&*keys)) {
        return;
    }
    if let Some(command) = app.settings.peek().command(&keys) {
        event.prevent_default();
        // What is typed in a field counts only once it is left. The text is no field.
        let is_field = |field: &HtmlElement| !field.is_content_editable();
        if let Some(field) = field.and_then(|field| field.dyn_into().ok()).filter(is_field) {
            let _ = field.blur().and_then(|()| field.focus());
        }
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
        let shown = app.editor.peek().part().map(|part| part.id());
        app.editor.write().show(id);
        app.run("close");
        shown.into_iter().for_each(|shown| app.editor.write().show(shown));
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
            onauxclick: move |event| if event.trigger_button() == Some(dioxus::html::input_data::MouseButton::Auxiliary) { close() },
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
