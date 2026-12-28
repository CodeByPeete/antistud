use dioxus::prelude::*;
use editor::{Clip, Editor, NarrowPlace, Part, Places, TextSide};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use web_sys::{ClipboardEvent, KeyboardEvent as Press};

use crate::app::{App, Overlay, Shelf, use_viewing};
use crate::controls::{Icon, IconButton, Splitter, Tabs};
use crate::overlays::{Ask, Notice, Search};
use crate::panels::{Colours, Parts, SelectionPanel, Tools};
use crate::popover::OpenPopover;
use crate::text::TextPlace;
use crate::views::{Canvas, Views};
use crate::{library, settings, work};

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

/// Hears every key as long as the page is there, wherever the focus is.
fn listen(app: App) {
    let hear = Closure::<dyn Fn(Press)>::new(move |event| press(app, &event)).into_js_value();
    let take = Closure::<dyn Fn(ClipboardEvent)>::new(move |event| paste(app, &event)).into_js_value();
    let write = Closure::<dyn Fn()>::new(move || begin_writing(app)).into_js_value();
    // On Linux the middle button pastes what was selected last. That is meant for texts, not for turning a view.
    let keep = Closure::<dyn Fn(web_sys::MouseEvent)>::new(|event: web_sys::MouseEvent| {
        if event.button() == 1 && !is_text(event.target()) {
            event.prevent_default();
        }
    });
    let keep = keep.into_js_value();
    if let Some(window) = web_sys::window() {
        // It only fails for things that are no functions.
        let _ = window.add_event_listener_with_callback("focusin", write.unchecked_ref());
        let _ = window.add_event_listener_with_callback("keydown", hear.unchecked_ref());
        let _ = window.add_event_listener_with_callback("paste", take.unchecked_ref());
        let _ = window.add_event_listener_with_callback("mouseup", keep.unchecked_ref());
        let _ = window.add_event_listener_with_callback("auxclick", keep.unchecked_ref());
    }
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
    let control = event.ctrl_key() || event.meta_key();
    let mut keys = String::new();
    // A sign like + needs Shift on some keyboards and not on others.
    let is_sign = event.key().chars().count() == 1 && !event.key().chars().all(char::is_alphanumeric);
    let shift = event.shift_key() && !is_sign;
    for (is_held, name) in [(control, "Ctrl+"), (event.alt_key(), "Alt+"), (shift, "Shift+")] {
        if is_held {
            keys.push_str(name);
        }
    }
    keys.push_str(&key(event));
    if keys == "Ctrl+K" {
        event.prevent_default();
        app.overlay.set(Some(Overlay::Search));
        return;
    }
    if is_typing() && !control {
        return;
    }
    let command = app.settings.peek().command(&keys, &app.editor.peek());
    if let Some(command) = command {
        // Texts are copied by the browser. What other programs copied only comes with its own event.
        if keys == PASTE || is_typing() && ["copy", "cut", "paste"].contains(&command.id) {
            return;
        }
        event.prevent_default();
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
    element.is_some_and(|element| element.closest("input, [contenteditable=true]").is_ok_and(|text| text.is_some()))
}

/// Whether keys go into some text.
pub fn is_typing() -> bool {
    is_in("input, select, [contenteditable=true]")
}

/// Whether the focus is on something that a selector matches.
fn is_in(selector: &str) -> bool {
    web_sys::window()
        .and_then(|window| window.document()?.active_element())
        .is_some_and(|element| element.matches(selector).unwrap_or(false))
}

/// What a key is called in the keys of a command.
fn key(event: &Press) -> String {
    match event.code() {
        code if code.starts_with("Numpad") && code != "NumpadEnter" => code,
        _ => match event.key() {
            key if key.chars().count() == 1 => key.to_uppercase(),
            key => key,
        },
    }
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
