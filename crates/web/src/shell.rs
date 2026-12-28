use std::cell::RefCell;

use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use editor::{Editor, Home, PartId, TypedColour};
use ldraw::{Colour, Document, Layer};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{HtmlElement, KeyboardEvent as Press};

use crate::app::{App, Overlay, use_viewing};
use crate::controls::{Icon, IconButton, Tabs};
use crate::device;
use crate::overlays::{Notice, Over};
use crate::panels::{Colours, Parts, Primitives, SelectionPanel, Tools};
use crate::text::TextPlace;
use crate::views::Views;
use crate::welcome::Welcome;
use crate::{safety, settings, window, work};

/// The whole page.
#[component]
pub fn Shell() -> Element {
    let app = App::provide();
    use_hook(|| {
        spawn_local(app.start());
        listen(app);
    });
    safety::use_safety(app);
    use_live_subfiles(app);
    window::use_link(app);
    work::use_worker(app);
    settings::use_kept(app);
    let places = use_viewing(|viewing| viewing.places)();
    let is_empty = use_memo(move || app.editor.read().part().is_none());
    let class = [
        ("app", true),
        ("no-left", !places.left),
        ("no-right", !places.right),
        ("no-text", !places.text),
        ("empty", is_empty()),
    ];
    let class = class.iter().filter(|(_, on)| *on).map(|(name, _)| *name).collect::<Vec<_>>().join(" ");
    let mut carried = app.carried;
    let drop_files = move |event: DragEvent| {
        event.prevent_default();
        let Some(event) = event.downcast::<web_sys::DragEvent>().cloned() else { return };
        spawn_local(async move {
            if let Some(files) = app.report(device::dropped(&event).await) {
                app.open_given(&files).await;
            }
        });
    };
    rsx! {
        div {
            class: if carried.read().is_some() { "{class} carrying" } else { "{class}" },
            ondragover: |event| event.prevent_default(),
            ondrop: drop_files,
            // A view has taken it by now.
            onpointerup: move |_| if carried.peek().is_some() { carried.set(None) },
            onpointercancel: move |_| if carried.peek().is_some() { carried.set(None) },
            Top {}
            aside { class: "side left", LeftSide {} }
            main { class: "work",
                Views {
                    if is_empty() {
                        Welcome {}
                    }
                    Notice {}
                }
                TextPlace {}
            }
            aside { class: "side right", RightSide {} }
            Over {}
        }
    }
}

/// Puts changed blocks of subfiles into their files at once, if the user wants that.
fn use_live_subfiles(mut app: App) {
    let mut last = use_hook(|| CopyValue::new(None::<Document>));
    use_effect(move || {
        let Some(now) = app.editor.read().part().map(|part| part.document().clone()) else { return };
        let is_new = !last.peek().as_ref().is_some_and(|last| last.is_same(&now));
        if is_new && !app.is_second && app.settings.read().compiles_subfiles {
            last.set(Some(now));
            // Lines that are only half there now are complete the next time.
            let _ = app.editor.write().update_subfiles(false);
        }
    });
}

/// Hears every key as long as the page is there, wherever the focus is.
fn listen(app: App) {
    let typed = RefCell::default();
    device::hear("keydown", move |event| press(app, &event, &typed));
}

/// Keys that every place to type in has a use for.
const KEYS_FOR_TYPING: [&str; 4] = ["Ctrl+A", "Ctrl+C", "Ctrl+V", "Ctrl+X"];

/// The keys of an event as commands name them, for example `Ctrl+Shift+S`.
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
    if event.location() == Press::DOM_KEY_LOCATION_NUMPAD && key.chars().all(|sign| sign.is_ascii_digit()) {
        keys.push_str(NUMBER_BLOCK);
    }
    keys + &if is_letter { key.to_uppercase() } else { key }
}

/// What stands before a key of the number block.
const NUMBER_BLOCK: &str = "Num";

/// Three digits on the number block name the colour of what is added next, Escape forgets them.
fn type_colour(mut app: App, keys: &str, typed: &RefCell<TypedColour>) -> bool {
    if keys == "Escape" {
        return typed.borrow_mut().clear();
    }
    let digit = keys.strip_prefix(NUMBER_BLOCK).and_then(|key| key.parse::<u8>().ok()).filter(|digit| *digit < 10);
    let Some(digit) = digit else { return false };
    let code = typed.borrow_mut().press(char::from(b'0' + digit), app.editor.peek().palette());
    if let Some(code) = code {
        app.editor.write().colour = Colour::Code(code);
        app.say(format!("The next line gets colour {code}"));
    }
    true
}

/// Runs the command that belongs to the pressed keys, if there is one.
fn press(mut app: App, event: &Press, typed: &RefCell<TypedColour>) {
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
    let is_typed = !(event.ctrl_key() || event.meta_key() || event.alt_key()) || KEYS_FOR_TYPING.contains(&&*keys);
    if field.is_some() && is_typed {
        return;
    }
    if keys == "Escape" && app.carried.peek().is_some() {
        app.carried.set(None);
        return app.editor.write().put_down(false);
    }
    if type_colour(app, &keys, typed) {
        return event.prevent_default();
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
    let is_review = app.review.read().is_some();
    rsx! {
        header { class: "top",
            IconButton { icon: "menu", label: "Menu", onclick: move |()| app.overlay.set(Some(Overlay::Menu)) }
            IconButton { icon: "panel-left", label: "Left side", onclick: move |()| app.run("left-side") }
            OpenParts {}
            if is_review {
                button { class: "push", onclick: move |_| app.run("end-review"), "End the review" }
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

/// Where a part is, for people.
fn whole_path(app: App, home: &Home) -> String {
    match home.layer {
        Layer::Beside => home.path.clone(),
        Layer::Project => format!("{}/{}", app.editor.read().project, home.path),
        Layer::Unofficial => format!("Unofficial parts/{}", home.path),
        Layer::Official => format!("Official parts/{}", home.path),
    }
}

fn position(app: App, id: PartId) -> Option<usize> {
    app.editor.peek().parts().iter().position(|part| part.id() == id)
}

/// Whether the pointer is in the right half of the tab it is over.
fn is_past_middle(event: &PointerEvent) -> Option<bool> {
    let event = event.downcast::<web_sys::PointerEvent>()?;
    let tab = event.target()?.dyn_into::<web_sys::Element>().ok()?.closest(".open-part").ok()??;
    let place = tab.get_bounding_client_rect();
    Some(f64::from(event.client_x()) > place.left() + place.width() / 2.0)
}

/// The open parts. Dragging changes their order.
#[component]
fn OpenParts() -> Element {
    let mut app = crate::app::use_app();
    let mut dragged = use_signal(|| None::<PartId>);
    let editor = app.editor.read();
    let shown = editor.part().map(|part| part.id());
    let close = move |part| {
        spawn_local(async move {
            app.close(part).await;
        });
    };
    rsx! {
        div { class: "open-parts", role: "tablist", aria_label: "Open parts",
            for (at , part) in editor.parts().iter().enumerate() {
                {
                    let id = part.id();
                    rsx! {
                        div {
                            key: "{id:?}",
                            class: if Some(id) == shown { "open-part on" } else { "open-part" },
                            title: whole_path(app, part.home()),
                            onpointerdown: move |event| {
                                if event.trigger_button() == Some(MouseButton::Primary) && !app.is_second {
                                    crate::controls::release_pointer(&event);
                                    dragged.set(Some(id));
                                }
                            },
                            onpointermove: move |event| {
                                let is_held = event.held_buttons().contains(MouseButton::Primary);
                                let Some(moved) = dragged().filter(|dragged| is_held && *dragged != id) else { return };
                                let is_left = position(app, moved).is_some_and(|from| from < at);
                                // Before its middle, the two would change places again and again.
                                if is_past_middle(&event) == Some(is_left) {
                                    app.editor.write().move_part(moved, at);
                                }
                            },
                            onpointerup: move |_| dragged.set(None),
                            onauxclick: move |event| {
                                if event.trigger_button() == Some(MouseButton::Auxiliary) {
                                    close(id);
                                }
                            },
                            button {
                                role: "tab",
                                translate: "no",
                                aria_selected: Some(id) == shown,
                                onclick: move |_| app.editor.write().show(id),
                                "{part.name()}"
                            }
                            if part.is_changed() {
                                i { class: "stud", title: "Not saved yet" }
                            }
                            IconButton { icon: "close", label: "Close {part.name()}", onclick: move |()| close(id) }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn LeftSide() -> Element {
    let mut chosen = use_signal(|| 0);
    rsx! {
        Tabs { label: "Take from", names: vec!["Parts".into(), "Primitives".into(), "Colours".into()], chosen: chosen(), onchoose: move |at| chosen.set(at) }
        div { class: "panel",
            match chosen() {
                0 => rsx! { Parts {} },
                1 => rsx! { Primitives {} },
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
