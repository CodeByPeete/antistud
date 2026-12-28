use dioxus::prelude::*;
use editor::{Editor, NarrowPlace, Part, PartId, Places, TextSide};
use tools::Clip;
use wasm_bindgen::JsCast;
use wasm_bindgen::convert::FromWasmAbi;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::{ClipboardEvent, DragEvent as Drop, Event, HtmlElement, KeyboardEvent as Press, MouseEvent};

use crate::app::{App, Overlay, Shelf, use_viewing};
use crate::controls::{Icon, IconButton, Splitter, Tabs};
use crate::overlays::{Ask, Notice, Search};
use crate::panels::{Colours, Parts, SelectionPanel, Tools};
use crate::popover::OpenPopover;
use crate::text::TextPlace;
use crate::views::{Canvas, Views};
use crate::{folder, library, settings, work};

/// How wide a side can be, in pixels.
const SIDES: [f64; 2] = [180.0, 420.0];
/// How much of the room the text can have beside the views.
const TEXT_SHARES: [f64; 2] = [0.05, 0.95];
/// Up to this width of the page only one side is open at first, but not where there is room for a single place anyway.
const NARROW: [f64; 2] = [640.0, 1000.0];

/// The whole page.
#[component]
pub fn Shell() -> Element {
    let app = App::provide();
    use_hook(|| {
        library::start(app);
        listen(app);
        close_left_side(app);
    });
    work::use_worker(app);
    settings::use_kept(app);
    use_followed_parts(app);
    Canvas::provide(app);
    let places = use_viewing(|viewing| viewing.places)();
    let is_beside = places.text && places.views && places.text_side != TextSide::Below;
    let class = [
        ("app", true),
        ("no-left", !places.left),
        ("no-right", !places.right),
        ("no-text", !places.text),
        ("no-views", !places.views),
        ("text-beside", is_beside),
        ("text-first", is_beside && places.text_side == TextSide::Left),
        ("shows-left", places.narrow == NarrowPlace::Library),
        ("shows-text", places.narrow == NarrowPlace::Text),
    ];
    let class = class.iter().filter(|(_, on)| *on).map(|(name, _)| *name).collect::<Vec<_>>().join(" ");
    // The usual widths depend on the width of the page.
    let usual = Places::default();
    let width =
        |name: &str, now: f64, usual: f64| if now == usual { String::new() } else { format!("{name}: {now}px;") };
    let left = width("--l", places.left_width, usual.left_width);
    let right = width("--r", places.right_width, usual.right_width);
    let overlay = *app.overlay.read();
    rsx! {
        div { class, style: "{left}{right}", onpointerdown: move |event| close_popover(app, &event),
            Top {}
            aside { class: "side left", LeftSide {} }
            Work { places }
            aside { class: "side right", RightSide {} }
            SideDividers { places }
            Narrow { place: places.narrow }
            Notice {}
            match overlay {
                Some(Overlay::Search) => rsx! { Search {} },
                Some(Overlay::Ask(command)) => rsx! { Ask { key: "{command.id}", id: command.id } },
                Some(Overlay::Popover(popover)) => rsx! { OpenPopover { popover } },
                None => rsx! {},
            }
        }
    }
}

/// Lets the views show the part that is worked on, whenever another one is.
fn use_followed_parts(mut app: App) {
    let open = use_memo(move || {
        let editor = app.editor.read();
        (editor.part().map(Part::id), editor.parts().iter().map(Part::id).collect::<Vec<_>>())
    });
    use_effect(move || {
        drop(open.read());
        app.viewing.with_mut(|viewing| viewing.follow(&app.editor.peek()));
    });
}

fn close_left_side(mut app: App) {
    let width = web_sys::window().and_then(|window| window.inner_width().ok()?.as_f64()).unwrap_or_default();
    if NARROW[0] < width && width <= NARROW[1] {
        app.viewing.with_mut(|viewing| viewing.places.left = false);
    }
}

/// Closes the open menu when something else is pressed. Its own button closes it itself.
fn close_popover(mut app: App, event: &PointerEvent) {
    if !matches!(*app.overlay.peek(), Some(Overlay::Popover(_))) {
        return;
    }
    let target = event.data().downcast::<web_sys::PointerEvent>().and_then(|event| event.target());
    let element = target.and_then(|target| target.dyn_into::<web_sys::Element>().ok());
    let is_inside = |element: web_sys::Element| element.closest(".popover, [aria-haspopup]").ok().flatten().is_some();
    if !element.is_some_and(is_inside) {
        app.overlay.set(None);
    }
}

/// The views and the text, with a line between them.
#[component]
fn Work(places: Places) -> Element {
    let mut app = crate::app::use_app();
    let mut room = use_signal(|| [0.0, 0.0]);
    let is_beside = places.text_side != TextSide::Below;
    let size = room()[usize::from(!is_beside)];
    let share = places.text_share;
    let style = match places.text_side {
        TextSide::Below => "left: 0; right: 0; bottom: calc(var(--t) - 8px)",
        TextSide::Left => "top: 0; bottom: 0; left: calc(var(--t) - 8px)",
        TextSide::Right => "top: 0; bottom: 0; right: calc(var(--t) - 8px)",
    };
    rsx! {
        main {
            class: "work",
            style: "--t: {share * 100.0}%",
            onresize: move |event| {
                if let Ok(size) = event.get_content_box_size() {
                    room.set([size.width, size.height]);
                }
            },
            if places.views {
                Views {}
            } else {
                section { class: "views-closed",
                    button { class: "apply", onclick: move |_| app.run("open-views"), "Show the part" }
                }
            }
            TextPlace {}
            if places.text && places.views {
                Splitter {
                    label: "Size of the text",
                    upright: is_beside,
                    style,
                    value: size * share,
                    reversed: places.text_side != TextSide::Left,
                    onchange: move |pixels: f64| {
                        let [least, most] = TEXT_SHARES;
                        let share = (pixels / size.max(1.0)).clamp(least, most);
                        app.viewing.with_mut(|viewing| viewing.places.text_share = share);
                    },
                }
            }
        }
    }
}

/// The lines beside the views that change how wide the sides are.
#[component]
fn SideDividers(places: Places) -> Element {
    let mut app = crate::app::use_app();
    let [least, most] = SIDES;
    rsx! {
        if places.left {
            Splitter {
                label: "Width of the left side",
                upright: true,
                style: "top: 44px; bottom: 8px; left: calc(var(--l) - 4px)",
                value: places.left_width,
                onchange: move |width: f64| {
                    app.viewing.with_mut(|viewing| viewing.places.left_width = width.clamp(least, most));
                },
            }
        }
        if places.right {
            Splitter {
                label: "Width of the right side",
                upright: true,
                style: "top: 44px; bottom: 8px; right: calc(var(--r) - 4px)",
                value: places.right_width,
                reversed: true,
                onchange: move |width: f64| {
                    app.viewing.with_mut(|viewing| viewing.places.right_width = width.clamp(least, most));
                },
            }
        }
    }
}

/// Chooses the place below the views where there is only room for one.
#[component]
fn Narrow(place: NarrowPlace) -> Element {
    let mut app = crate::app::use_app();
    let places = [
        (NarrowPlace::Library, "subpart", "Library"),
        (NarrowPlace::Change, "face", "Change"),
        (NarrowPlace::Text, "text", "Text"),
    ];
    rsx! {
        nav { class: "places",
            for (this, icon, name) in places {
                button {
                    class: if this == place { "on" },
                    aria_pressed: this == place,
                    onclick: move |_| app.viewing.with_mut(|viewing| viewing.places.narrow = this),
                    Icon { name: icon }
                    "{name}"
                }
            }
        }
    }
}

/// Hears every key as long as the page is there, wherever the focus is, and takes files that are dropped on it.
fn listen(app: App) {
    hear("keydown", move |event: Press| press(app, &event));
    hear("paste", move |event: ClipboardEvent| paste(app, &event));
    hear("focusin", move |_: Event| begin_writing(app));
    // On Linux the middle button pastes what was selected last. That is meant for texts, not for turning a view.
    for name in ["mouseup", "auxclick"] {
        hear(name, |event: MouseEvent| {
            if event.button() == 1 && !is_text(event.target()) {
                event.prevent_default();
            }
        });
    }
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
    hear("beforeunload", move |event: Event| {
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

/// Commands that every place to type in does by itself.
const FOR_TEXTS: [&str; 4] = ["select-all", "copy", "cut", "paste"];

/// The name of the pressed keys, as [`editor::Command::keys`] has it.
pub fn keys_of(event: &Press) -> String {
    let mut keys = String::new();
    let control = event.ctrl_key() || event.meta_key();
    let key = event.key();
    let key = match event.code() {
        code if code.starts_with("Numpad") && code != "NumpadEnter" => code,
        _ if key.chars().count() == 1 => key.to_uppercase(),
        _ => key,
    };
    // A sign like + needs Shift on some keyboards and not on others.
    let is_sign = key.chars().count() == 1 && !key.chars().all(char::is_alphanumeric);
    for (is_held, name) in [(control, "Ctrl+"), (event.alt_key(), "Alt+"), (event.shift_key() && !is_sign, "Shift+")] {
        if is_held {
            keys.push_str(name);
        }
    }
    keys + &key
}

/// Runs the command that belongs to the pressed keys, if there is one.
fn press(mut app: App, event: &Press) {
    let overlay = *app.overlay.peek();
    if matches!(overlay, Some(Overlay::Search | Overlay::Ask(_))) || event.default_prevented() {
        return;
    }
    if overlay.is_some() && event.key() == "Escape" {
        app.overlay.set(None);
        focus("[aria-haspopup][aria-expanded=true]");
        return;
    }
    let keys = keys_of(event);
    if keys == "Ctrl+K" {
        event.prevent_default();
        app.overlay.set(Some(Overlay::Search));
        return;
    }
    let field = focused().filter(|element| element.matches(TEXTS).unwrap_or(false));
    if field.is_some() && !keys.starts_with("Ctrl+") {
        return;
    }
    let command = app.settings.peek().command(&keys, &app.editor.peek());
    if let Some(command) = command {
        // What other programs copied only comes with its own event.
        if keys == PASTE || field.is_some() && FOR_TEXTS.contains(&command.id) {
            return;
        }
        event.prevent_default();
        // What is typed in a field counts only once it is left. The text is no field.
        let is_field = |field: &HtmlElement| !field.is_content_editable();
        if let Some(field) = field.and_then(|field| field.dyn_into().ok()).filter(is_field) {
            let _ = field.blur().and_then(|()| field.focus());
        }
        app.run(command.id);
    }
}

/// Ends adding shapes by hand as soon as somebody goes on in the text.
fn begin_writing(mut app: App) {
    if is_in("[contenteditable=true]") && app.viewing.peek().adding.is_some() {
        app.viewing.write().adding = None;
    }
}

/// The keys with which browsers paste.
const PASTE: &str = "Ctrl+V";

/// Puts what was copied into the part: lines from any program, or else what was copied last here.
fn paste(mut app: App, event: &ClipboardEvent) {
    if is_typing() || event.default_prevented() {
        return;
    }
    let text = event.clipboard_data().and_then(|data| data.get_data("text/plain").ok());
    match text.and_then(|text| Clip::read(&text)) {
        Some(clip) => {
            app.change(|editor| editor.paste(&clip, &mut app.viewing.write()));
        }
        None => app.run("paste"),
    }
}

/// Whether somebody can write in what an event happened to.
fn is_text(target: Option<web_sys::EventTarget>) -> bool {
    let element = target.and_then(|target| target.dyn_into::<web_sys::Element>().ok());
    element.is_some_and(|element| element.closest(TEXTS).is_ok_and(|text| text.is_some()))
}

/// Everything that keys go into.
const TEXTS: &str = "input, textarea, select, [contenteditable=true]";

/// Whether keys go into some text.
pub fn is_typing() -> bool {
    is_in(TEXTS)
}

/// Whether the focus is on something that a selector matches.
fn is_in(selector: &str) -> bool {
    focused().is_some_and(|element| element.matches(selector).unwrap_or(false))
}

fn focused() -> Option<web_sys::Element> {
    web_sys::window()?.document()?.active_element()
}

fn focus(selector: &str) {
    let element = web_sys::window().and_then(|window| window.document()?.query_selector(selector).ok()?);
    if let Some(element) = element.and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok()) {
        // Without it, the next Tab starts from the top of the page.
        let _ = element.focus();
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
    let mut app = crate::app::use_app();
    const SHELVES: [(Shelf, &str); 2] = [(Shelf::Parts, "Parts"), (Shelf::Colours, "Colours")];
    let shown = *app.shelf.read();
    rsx! {
        Tabs {
            label: "Take from",
            names: SHELVES.map(|(_, name)| name.to_owned()).to_vec(),
            chosen: SHELVES.iter().position(|(shelf, _)| *shelf == shown).unwrap_or_default(),
            onchoose: move |at: usize| app.shelf.set(SHELVES[at].0),
        }
        div { class: "panel",
            match shown {
                Shelf::Parts => rsx! { Parts {} },
                Shelf::Colours => rsx! { Colours {} },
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
