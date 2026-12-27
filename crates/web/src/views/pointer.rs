use std::cell::RefCell;
use std::rc::Rc;

use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use editor::{Button, Deed, Hand, Held, Press, Sight};
use wasm_bindgen::JsCast;

use super::canvas::Canvas;
use crate::app::{App, Overlay};
use crate::popover::{Menu, Popover};

/// What to do when something happens on the canvas.
#[derive(Clone, Copy)]
pub struct Handlers {
    pub down: Callback<PointerEvent>,
    pub moved: Callback<PointerEvent>,
    pub up: Callback<PointerEvent>,
    pub cancel: Callback,
    pub leave: Callback,
    pub wheel: Callback<WheelEvent>,
}

/// How many pixels a wheel gives for one notch.
const NOTCH: f64 = 100.0;

/// Connects the events of the canvas with the [`Hand`].
pub fn use_pointer(mut app: App, canvas: &Canvas) -> Handlers {
    let hand = use_hook(|| Rc::new(RefCell::new(Hand::default())));
    let act = {
        let canvas = canvas.clone();
        move |act: &mut dyn FnMut(&mut Hand, &Sight<'_>) -> Vec<Deed>| {
            let deeds = canvas.with_stages(|stages| {
                let (editor, viewing) = (app.editor.peek(), app.viewing.peek());
                act(
                    &mut hand.borrow_mut(),
                    &Sight { editor: &editor, viewing: &viewing, stages, room: *canvas.room.peek() },
                )
            });
            for deed in deeds {
                perform(app, deed);
            }
        }
    };
    let down = use_callback({
        let act = act.clone();
        move |event: PointerEvent| {
            capture(&event);
            app.overlay.set(None);
            act(&mut |hand, sight| hand.press(sight, press_of(&event)));
        }
    });
    let moved = use_callback({
        let act = act.clone();
        move |event: PointerEvent| {
            let (at, held) = (place(&event), held(event.modifiers()));
            act(&mut |hand, sight| hand.moved(sight, event.pointer_id(), at, held));
        }
    });
    let up = use_callback({
        let act = act.clone();
        move |event: PointerEvent| {
            act(&mut |hand, sight| hand.release(sight, event.pointer_id(), held(event.modifiers())));
        }
    });
    let cancel = use_callback({
        let act = act.clone();
        move |()| act(&mut |hand, _| hand.cancel())
    });
    let leave = use_callback(|()| {});
    let wheel = use_callback({
        let canvas = canvas.clone();
        move |event: WheelEvent| {
            event.prevent_default();
            let point = event.element_coordinates();
            let viewing = app.viewing.peek();
            let frames = viewing.frames(*canvas.room.peek());
            let Some((eye, frame)) = frames.into_iter().find(|(_, frame)| frame.area.contains(point.x, point.y)) else {
                return;
            };
            let notches = event.delta().strip_units().y / NOTCH;
            // Two fingers on a touch pad arrive as a wheel with Control. They mean what is between them, and outwards
            // is always nearer.
            let is_pinch = event.modifiers().ctrl();
            let inverts = viewing.mouse.inverts_wheel;
            drop(viewing);
            app.viewing.with_mut(|viewing| {
                if is_pinch {
                    let (x, y) = (point.x - frame.area.x, point.y - frame.area.y);
                    viewing.look(eye, frame.camera.zoomed((-notches).exp(), &frame, x, y));
                } else {
                    viewing.zoom(eye, if inverts { -notches } else { notches });
                }
            });
        }
    });
    Handlers { down, moved, up, cancel, leave, wheel }
}

/// Lets a deed of the hand happen. Only what it changes is told to have changed.
fn perform(mut app: App, deed: Deed) {
    match deed {
        Deed::View(deed) => app.viewing.with_mut(|viewing| deed.apply(viewing)),
        Deed::Edit(deed) => drop(app.change(|editor| deed.apply(editor))),
        Deed::Menu(eye, [x, y]) => app.overlay.set(Popover::over_views(Menu::View(eye), x, y).map(Overlay::Popover)),
    }
}

fn place(event: &PointerEvent) -> [f64; 2] {
    let point = event.element_coordinates();
    [point.x, point.y]
}

fn held(keys: Modifiers) -> Held {
    Held { shift: keys.shift(), control: keys.ctrl() || keys.meta(), alt: keys.alt() }
}

fn press_of(event: &PointerEvent) -> Press {
    let button = match event.trigger_button() {
        _ if event.pointer_type() == "touch" => Button::Finger,
        Some(MouseButton::Auxiliary) => Button::Middle,
        Some(MouseButton::Secondary) => Button::Right,
        _ => Button::Left,
    };
    Press { pointer: event.pointer_id(), at: place(event), button }
}

/// Hears the pointer even when it leaves the canvas.
fn capture(event: &PointerEvent) {
    if let Some(pressed) = event.data().downcast::<web_sys::PointerEvent>()
        && let Some(element) = pressed.target().and_then(|target| target.dyn_into::<web_sys::Element>().ok())
    {
        // Without it, only moves outside the canvas are missed.
        let _ = element.set_pointer_capture(pressed.pointer_id());
    }
}
