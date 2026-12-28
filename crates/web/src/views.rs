//! The part in 3D: one canvas for all views, and what lies over it.

mod canvas;
mod dock;
mod menus;
mod over;
mod pointer;
mod status;
mod tones;

use dioxus::prelude::*;
use editor::Viewing;
use viewport::{Area, Layout, Viewpoint};

use crate::app::{Overlay, use_app, use_viewing};
use crate::controls::Splitter;
use crate::popover::{Menu, Popover};
pub use canvas::Canvas;
use dock::{Dock, ViewTools};
pub use menus::{AddMenu, DisplayMenu, HandlesMenu, LayoutMenu, SelectMenu, SnapMenu, UnitsMenu, ViewMenu};
use over::Over;
use pointer::{Handlers, use_pointer};
use status::Status;
pub use tones::TonesMenu;

/// The part from one or several sides.
#[component]
pub fn Views() -> Element {
    let app = use_app();
    let canvas = use_context::<Canvas>();
    let Handlers { down, moved, up, cancel, leave, twice, wheel } = use_pointer(app, &canvas);
    let mount = {
        let canvas = canvas.clone();
        move |event: Event<MountedData>| canvas.mount(&event)
    };
    let resize = move |event: Event<ResizeData>| {
        if let Ok(size) = event.get_content_box_size() {
            canvas.resize(Area { x: 0.0, y: 0.0, width: size.width, height: size.height });
        }
    };
    let themes = use_viewing(|viewing| viewing.themes);
    rsx! {
        section { class: "views", style: tones::style(&themes.read()),
            canvas {
                class: "scene",
                aria_label: "The part in 3D",
                tabindex: 0,
                onmounted: mount,
                onresize: resize,
                onpointerdown: move |event| down.call(event),
                onpointermove: move |event| moved.call(event),
                onpointerup: move |event| up.call(event),
                onpointercancel: move |_| cancel.call(()),
                onpointerleave: move |_| leave.call(()),
                ondoubleclick: move |event| twice.call(event),
                onwheel: move |event| wheel.call(event),
                oncontextmenu: move |event| event.prevent_default(),
            }
            Over {}
            Frames {}
            ViewTools {}
            Status {}
            Dock {}
        }
    }
}

/// What the name of a view says.
fn title(viewing: &Viewing, eye: usize) -> &'static str {
    Viewpoint::of(&viewing.eyes[eye].camera).map_or("Free", Viewpoint::name)
}

/// The names of the views and the lines between them.
#[component]
fn Frames() -> Element {
    let mut app = use_app();
    let canvas = use_context::<Canvas>();
    let room = *canvas.room.read();
    let layout = use_viewing(|viewing| viewing.layout.clone());
    let titles = use_viewing(|viewing| {
        let named = (0..viewing.eyes.len()).map(|eye| title(viewing, eye));
        (named.collect::<Vec<_>>(), viewing.active)
    });
    let (titles, active) = titles();
    let layout = layout.read();
    // While a layout changes, one of both may still be from before.
    let mut areas = layout.areas(room);
    areas.sort_unstable_by_key(|(eye, _)| *eye);
    let areas = areas.into_iter().filter_map(|(eye, area)| Some((eye, area, *titles.get(eye)?)));
    rsx! {
        for (eye, area, title) in areas {
            button {
                key: "{eye}",
                class: if eye == active && *layout != Layout::One(eye) { "view-name on" } else { "view-name" },
                style: "left: {area.x}px; top: {area.y}px",
                aria_haspopup: "dialog",
                onclick: move |event| {
                    app.overlay.set(Popover::beside(Menu::View(eye), &event).map(Overlay::Popover));
                },
                "{title}"
            }
        }
        for divider in layout.dividers(room) {
            {
                let viewport::Divider { split, direction, share, room } = divider;
                let upright = direction == viewport::Direction::Across;
                let (whole, line, style) = if upright {
                    let (at, line) = (room.x + (room.width * share).round(), format!("height: {}px; width: 1px", room.height));
                    let place = format!("left: {}px; top: {}px; height: {}px", at - 8.0, room.y, room.height);
                    (room.width, format!("left: {at}px; top: {}px; {line}", room.y), place)
                } else {
                    let (at, line) = (room.y + (room.height * share).round(), format!("width: {}px; height: 1px", room.width));
                    let place = format!("top: {}px; left: {}px; width: {}px", at - 8.0, room.x, room.width);
                    (room.height, format!("top: {at}px; left: {}px; {line}", room.x), place)
                };
                rsx! {
                    i { key: "{split}", class: "view-divider", style: line }
                    Splitter {
                        label: if upright { "Width of the left view" } else { "Height of the upper view" },
                        upright,
                        style,
                        value: whole * share,
                        onchange: move |size: f64| {
                            app.viewing.with_mut(|viewing| viewing.layout.share(split, size / whole.max(1.0)));
                        },
                    }
                }
            }
        }
    }
}
