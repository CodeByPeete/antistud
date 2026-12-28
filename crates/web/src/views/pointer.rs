use std::cell::RefCell;
use std::rc::Rc;
use viewport::Held;

use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use editor::{Button, Deed, EditDeed, Hand, Hint, Part, Press, Sight};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

use super::canvas::{Canvas, Doing};
use crate::app::{App, Overlay};
use crate::controls::capture;
use crate::popover::{Menu, Popover};
use crate::shell::is_typing;

/// What to do when something happens on the canvas.
#[derive(Clone, Copy)]
pub struct Handlers {
    pub down: Callback<PointerEvent>,
    pub moved: Callback<PointerEvent>,
    pub up: Callback<PointerEvent>,
    pub cancel: Callback,
    pub leave: Callback,
    pub twice: Callback<MouseEvent>,
    pub wheel: Callback<WheelEvent>,
}

/// How many pixels a wheel gives for one notch.
const NOTCH: f64 = 100.0;

/// Connects the events of the canvas with the [`Hand`].
pub fn use_pointer(mut app: App, canvas: &Canvas) -> Handlers {
    let mut here = canvas.pointer;
    let hand = use_hook(|| Rc::new(RefCell::new(Hand::default())));
    let aim = {
        let (canvas, hand) = (canvas.clone(), hand.clone());
        move |at: Option<[f64; 2]>| {
            let (editor, viewing) = (app.editor.peek(), app.viewing.peek());
            let aimed = at.and_then(|at| {
                canvas.with_stages(|stages| {
                    let sight = Sight { editor: &editor, viewing: &viewing, stages, room: *canvas.room.peek() };
                    hand.borrow().aims_at(&sight, at)
                })
            });
            let mut hint = canvas.hint;
            let before = hint.peek().as_ref().map(|(eye, hint)| (*eye, hint.picked.clone()));
            if aimed != before {
                let shown =
                    |(eye, picked): (usize, _)| Some((eye, Hint::new(&editor, viewing.eyes.get(eye)?.part?, picked)));
                hint.set(aimed.and_then(shown));
            }
        }
    };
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
            let now = {
                let hand = hand.borrow();
                Doing { is_busy: hand.is_busy(), band: hand.band(), motion: hand.motion() }
            };
            let mut deed = canvas.deed;
            if *deed.peek() != now {
                deed.set(now);
            }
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
        let (act, aim) = (act.clone(), aim.clone());
        move |event: PointerEvent| {
            let (at, held) = (place(&event), held(event.modifiers()));
            here.set(Some(at));
            act(&mut |hand, sight| hand.moved(sight, event.pointer_id(), at, held));
            // A finger hides what it is over, and only moves while it is pressed.
            aim((event.pointer_type() != "touch").then_some(at));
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
    let twice = use_callback({
        let act = act.clone();
        move |event: MouseEvent| {
            let point = event.element_coordinates();
            act(&mut |hand, sight| hand.press_twice(sight, [point.x, point.y]));
        }
    });
    let leave = use_callback(move |()| {
        here.set(None);
        aim(None);
    });
    let wheel = use_callback({
        let canvas = canvas.clone();
        move |event: WheelEvent| {
            event.prevent_default();
            if canvas.deed.peek().is_busy {
                return;
            }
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
    use_hook(|| listen(act, here));
    Handlers { down, moved, up, cancel, leave, twice, wheel }
}

/// Lets a deed of the hand happen. Only what it changes is told to have changed.
fn perform(mut app: App, deed: Deed) {
    match deed {
        Deed::View(deed) => app.viewing.with_mut(|viewing| deed.apply(viewing)),
        Deed::Edit(deed) => {
            let selects = matches!(*deed, EditDeed::Select(..));
            app.change(|editor| deed.apply(editor, &app.viewing.peek()));
            let line = app.editor.peek().part().filter(|_| selects).and_then(Part::first_selected);
            if line.is_some() {
                app.viewing.write().writing.reveal = line;
            }
        }
        Deed::Fail(problem) => app.say(problem.to_string()),
        Deed::Menu(eye, [x, y]) => app.overlay.set(Popover::over_views(Menu::View(eye), x, y).map(Overlay::Popover)),
    }
}

/// The keys that act like the left, the middle and the right button at the place where the pointer is.
const KEYS: [(&str, Button); 3] = [("KeyK", Button::Left), ("KeyM", Button::Middle), ("KeyL", Button::Right)];
/// What the pointer of these keys is called. Real pointers have other numbers.
const KEY_POINTER: i32 = -1;

/// Lets keys act like the buttons of the mouse, for hands that can't press and move at once.
fn listen(act: impl Fn(&mut dyn FnMut(&mut Hand, &Sight<'_>) -> Vec<Deed>) + 'static, here: Signal<Option<[f64; 2]>>) {
    let hear = move |event: web_sys::KeyboardEvent| {
        let Some((_, button)) = KEYS.into_iter().find(|(code, _)| *code == event.code()) else { return };
        let is_down = event.type_() == "keydown";
        if is_down && (event.repeat() || is_typing() || event.ctrl_key() || event.meta_key()) {
            return;
        }
        if let Some(at) = *here.peek() {
            act(&mut |hand, sight| match is_down {
                true => hand.press(sight, Press { pointer: KEY_POINTER, at, button }),
                false => hand.release(sight, KEY_POINTER, Held::default()),
            });
        }
    };
    let hear = Closure::<dyn Fn(_)>::new(hear).into_js_value();
    for kind in ["keydown", "keyup"] {
        if let Some(window) = web_sys::window() {
            // It only fails for things that are no functions.
            let _ = window.add_event_listener_with_callback(kind, hear.unchecked_ref());
        }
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
