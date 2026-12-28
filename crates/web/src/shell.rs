use std::cell::RefCell;

use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use editor::{Done, Editor, Home, NarrowPlace, Part, PartId, Places, Request, TextSide, TypedColour};
use ldraw::{Colour, Document, Layer};
use tools::Clip;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{ClipboardEvent, Event, HtmlElement, KeyboardEvent as Press, MouseEvent};

use crate::app::{App, Overlay, Shelf, use_viewing};
use crate::controls::{Icon, IconButton, Splitter, Tabs};
use crate::device;
use crate::overlays::{Notice, Over};
use crate::panels::{Colours, Parts, Primitives, SelectionPanel, Tools};
use crate::text::TextPlace;
use crate::views::{Canvas, Views};
use crate::welcome::Welcome;
use crate::{safety, settings, window, work};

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
        spawn_local(app.start());
        listen(app);
        close_left_side(app);
    });
    safety::use_safety(app);
    use_live_subfiles(app);
    window::use_link(app);
    work::use_worker(app);
    settings::use_kept(app);
    use_followed_parts(app);
    Canvas::provide(app);
    let places = use_viewing(|viewing| viewing.places)();
    let is_empty = use_memo(move || app.editor.read().part().is_none());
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
        ("empty", is_empty()),
    ];
    let class = class.iter().filter(|(_, on)| *on).map(|(name, _)| *name).collect::<Vec<_>>().join(" ");
    // The usual widths depend on the width of the page.
    let usual = Places::default();
    let width =
        |name: &str, now: f64, usual: f64| if now == usual { String::new() } else { format!("{name}: {now}px;") };
    let left = width("--l", places.left_width, usual.left_width);
    let right = width("--r", places.right_width, usual.right_width);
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
            style: "{left}{right}",
            onpointerdown: move |event| close_popover(app, &event),
            class: if carried.read().is_some() { "{class} carrying" } else { "{class}" },
            ondragover: |event| event.prevent_default(),
            ondrop: drop_files,
            // A view has taken it by now.
            onpointerup: move |_| if carried.peek().is_some() { carried.set(None) },
            onpointercancel: move |_| if carried.peek().is_some() { carried.set(None) },
            Top {}
            aside { class: "side left", LeftSide {} }
            Work { places, is_empty: is_empty() }
            aside { class: "side right", RightSide {} }
            SideDividers { places }
            Narrow { place: places.narrow }
            Over {}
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
    if app.overlay.peek().as_ref().is_none_or(|overlay| overlay.menu().is_none()) {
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
fn Work(places: Places, is_empty: bool) -> Element {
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
                Views { is_empty,
                    if is_empty {
                        Welcome {}
                    }
                    Notice {}
                }
            } else {
                section { class: "views-closed",
                    if is_empty {
                        Welcome {}
                    } else {
                        button { class: "apply", onclick: move |_| app.run("open-views"), "Show the part" }
                    }
                    Notice {}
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
    device::hear("paste", move |event: ClipboardEvent| paste(app, &event));
    device::hear("copy", move |event: ClipboardEvent| copy(app, &event, "Ctrl+C"));
    device::hear("cut", move |event: ClipboardEvent| copy(app, &event, "Ctrl+X"));
    device::hear("focusin", move |_: Event| begin_writing(app));
    // On Linux the middle button pastes what was selected last. That is meant for texts, not for turning a view.
    for name in ["mouseup", "auxclick"] {
        device::hear(name, |event: MouseEvent| {
            if event.button() == 1 && !is_text(event.target()) {
                event.prevent_default();
            }
        });
    }
}

/// Commands that every place to type in does by itself.
const FOR_TEXTS: [&str; 4] = ["select-all", "copy", "cut", "paste"];

/// The keys of an event as commands name them, for example `Ctrl+Shift+S`.
pub fn keys_of(event: &Press) -> String {
    let mut keys = String::new();
    let control = event.ctrl_key() || event.meta_key();
    let key = event.key();
    // The number block has arrows instead of digits while Shift is held.
    let digit = event.code().strip_prefix("Numpad").and_then(|digit| digit.parse::<u8>().ok());
    let key = match digit.filter(|_| control || event.alt_key() || key.parse::<u8>().is_ok()) {
        Some(digit) => format!("{NUMBER_BLOCK}{digit}"),
        None if key.chars().count() == 1 => key.to_uppercase(),
        None => key,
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
    let (is_open, has_menu) = {
        let overlay = app.overlay.peek();
        (overlay.is_some(), overlay.as_ref().is_some_and(|overlay| overlay.menu().is_some()))
    };
    if is_open && !has_menu || event.default_prevented() {
        return;
    }
    if has_menu && event.key() == "Escape" {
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
    if field.is_some() && !(event.ctrl_key() || event.meta_key() || event.alt_key()) {
        return;
    }
    if keys == "Escape" && app.carried.peek().is_some() {
        app.carried.set(None);
        return app.editor.write().put_down(false);
    }
    if type_colour(app, &keys, typed) {
        return event.prevent_default();
    }
    let command = app.settings.peek().command(&keys, &app.editor.peek());
    if let Some(command) = command {
        if BY_BROWSER.contains(&(keys.as_str(), command.id)) || field.is_some() && FOR_TEXTS.contains(&command.id) {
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

/// Keys for which browsers have events of their own. Only those give the clipboard at once.
const BY_BROWSER: [(&str, &str); 3] = [("Ctrl+C", "copy"), ("Ctrl+X", "cut"), ("Ctrl+V", "paste")];

/// Gives what is selected in the part to other programs, unless somebody copies a text of the page.
fn copy(app: App, event: &ClipboardEvent, keys: &str) {
    let is_covered = app.overlay.peek().as_ref().is_some_and(|overlay| overlay.menu().is_none());
    if is_typing() || is_covered || event.default_prevented() {
        return;
    }
    let command = app.settings.peek().command(keys, &app.editor.peek());
    let done = command.and_then(|command| app.begin(command.id));
    let Some(Done { request: Some(Request::Copy(text)), .. }) = done else { return };
    let given = event.clipboard_data().map(|data| data.set_data("text/plain", &text));
    if matches!(given, Some(Ok(()))) {
        event.prevent_default();
    }
}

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
    let mut app = crate::app::use_app();
    const SHELVES: [(Shelf, &str); 3] =
        [(Shelf::Parts, "Parts"), (Shelf::Primitives, "Primitives"), (Shelf::Colours, "Colours")];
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
                Shelf::Primitives => rsx! { Primitives {} },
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
