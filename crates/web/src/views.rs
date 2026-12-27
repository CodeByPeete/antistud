use std::cell::RefCell;
use std::rc::Rc;

use decimal::Decimal;
use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use editor::{Aim, Stage, Target, Theme};
use mesh::Placement;
use tools::{Selection, keyed};
use viewport::{Area, Camera, Frame, Renderer, Screen, SurfaceTarget, View};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Element as Node, HtmlCanvasElement};

use crate::app::{App, use_app, use_viewing};
use crate::controls::Icon;
use crate::library;

/// The views of the part and what is needed to draw them.
struct Canvas {
    app: App,
    stage: Stage,
    /// The canvas on the page, once it is there.
    element: Option<HtmlCanvasElement>,
    graphics: Option<(Renderer, Screen)>,
    /// Whether the scene has to be made again.
    is_stale: bool,
    /// Whether a frame is asked for already.
    is_waiting: bool,
    /// The part that the camera was fitted to.
    fitted: Option<editor::PartId>,
}

type Shared = Rc<RefCell<Canvas>>;

/// How often the graphics chip may go away before the page gives up.
const MOST_LOSSES: usize = 10;

/// Gets the graphics chip ready, and again whenever it went away, for example because the machine slept.
async fn keep_graphics(app: App, canvas: Shared, element: HtmlCanvasElement) {
    for _ in 0..MOST_LOSSES {
        match Renderer::for_screen(SurfaceTarget::Canvas(element.clone())).await {
            Ok((renderer, screen, lost)) => {
                canvas.borrow_mut().graphics = Some((renderer, screen));
                redraw(&canvas);
                if lost.await.is_err() {
                    return;
                }
                canvas.borrow_mut().graphics = None;
            }
            Err(error) => return app.say(error.to_string()),
        }
    }
    app.say("The graphics chip keeps failing. Reload the page to try again.");
}

/// Draws soon, together with everything else that happens until then.
fn redraw(canvas: &Shared) {
    if std::mem::replace(&mut canvas.borrow_mut().is_waiting, true) {
        return;
    }
    let shared = Rc::clone(canvas);
    let draw = Closure::once_into_js(move || shared.borrow_mut().draw());
    if let Some(window) = web_sys::window() {
        // It only fails for things that are no functions.
        let _ = window.request_animation_frame(draw.unchecked_ref());
    }
}

impl Canvas {
    /// The size of the canvas on the page and how many pixels of the screen each of its pixels has.
    fn size(&self) -> Option<(f64, f64, f64)> {
        let element = self.element.as_ref()?;
        let ratio = web_sys::window()?.device_pixel_ratio();
        Some((element.client_width().into(), element.client_height().into(), ratio))
    }

    fn view(&self, camera: Camera, ratio: f64, width: f64, height: f64) -> View {
        let camera = Camera { scale: camera.scale * ratio, ..camera };
        let area = Area { width: width * ratio, height: height * ratio, ..Area::default() };
        let viewing = self.app.viewing.peek();
        self.stage.view(Frame { camera, area }, &viewing.eye().display, &viewing, &self.theme())
    }

    /// The view at the pointer, measured in pixels of the page.
    fn page_view(&self) -> Option<View> {
        let (width, height, _) = self.size()?;
        let camera = self.app.viewing.peek().eye().camera;
        Some(self.view(camera, 1.0, width, height))
    }

    fn theme(&self) -> Theme {
        let is_dark = web_sys::window()
            .and_then(|window| window.match_media("(prefers-color-scheme: dark)").ok()?)
            .is_some_and(|query| query.matches());
        if is_dark { Theme::DARK } else { Theme::LIGHT }
    }

    fn draw(&mut self) {
        self.is_waiting = false;
        let Some((width, height, ratio)) = self.size().filter(|(width, height, _)| width * height > 0.0) else {
            return;
        };
        let mut app = self.app;
        if std::mem::take(&mut self.is_stale) {
            let editor = app.editor.peek();
            let missing = self.stage.refresh(&editor, &app.viewing.peek());
            let part = editor.part().map(|part| part.id());
            if part != self.fitted && missing.is_empty() {
                self.fitted = part;
                let fitted = self.stage.fitting(app.viewing.peek().eye().camera, width, height);
                spawn_local(async move { app.viewing.write().eye_mut().camera = fitted });
            }
            library::load(app, missing);
        }
        let view = self.view(app.viewing.peek().eye().camera, ratio, width, height);
        let Some((renderer, screen)) = &mut self.graphics else { return };
        let size = [width * ratio, height * ratio].map(|size| size.round() as u32);
        renderer.show(screen, size, self.stage.scene(), &[view]);
    }
}

/// What the pointer is doing.
#[derive(Clone, Copy, PartialEq)]
enum Gesture {
    /// Pressed, but not moved yet.
    Press {
        select_more: bool,
        pans: bool,
        grabs: bool,
    },
    Turn,
    Pan,
    /// Moves what is selected.
    Drag,
}

/// The part in 3D.
#[component]
pub fn Views() -> Element {
    let app = use_app();
    let canvas = use_hook(|| {
        Rc::new(RefCell::new(Canvas {
            app,
            stage: Stage::default(),
            element: None,
            graphics: None,
            is_stale: true,
            is_waiting: false,
            fitted: None,
        }))
    });
    let display =
        use_viewing(|viewing| (viewing.main, viewing.eyes.iter().map(|eye| eye.display.clone()).collect::<Vec<_>>()));
    use_effect({
        let canvas = Rc::clone(&canvas);
        move || {
            drop((app.editor.read(), display.read()));
            canvas.borrow_mut().is_stale = true;
            redraw(&canvas);
        }
    });
    use_effect({
        let canvas = Rc::clone(&canvas);
        move || {
            drop(app.viewing.read());
            redraw(&canvas);
        }
    });
    let pointer = use_pointer(app, &canvas);
    let mount = {
        let canvas = Rc::clone(&canvas);
        move |event: Event<MountedData>| {
            let Some(element) = event.downcast::<Node>().and_then(|node| node.dyn_ref::<HtmlCanvasElement>()) else {
                return;
            };
            let element = element.clone();
            canvas.borrow_mut().element = Some(element.clone());
            let canvas = Rc::clone(&canvas);
            spawn_local(keep_graphics(app, canvas, element));
        }
    };
    let resize = {
        let canvas = Rc::clone(&canvas);
        move |_| redraw(&canvas)
    };
    let PointerHandlers { down, moved, up, wheel } = pointer;
    rsx! {
        section { class: "views",
            canvas {
                aria_label: "The part in 3D",
                onmounted: mount,
                onresize: resize,
                onpointerdown: move |event| down.call(event),
                onpointermove: move |event| moved.call(event),
                onpointerup: move |event| up.call(event),
                onwheel: move |event| wheel.call(event),
                oncontextmenu: move |event| event.prevent_default(),
            }
            Dock {}
        }
    }
}

#[derive(Clone, Copy)]
struct PointerHandlers {
    down: Callback<PointerEvent>,
    moved: Callback<PointerEvent>,
    up: Callback<PointerEvent>,
    wheel: Callback<WheelEvent>,
}

fn use_pointer(mut app: App, canvas: &Shared) -> PointerHandlers {
    let mut gesture = use_signal(|| None::<Gesture>);
    let mut start = use_signal(|| (0.0, 0.0));
    let mut last = use_signal(|| (0.0, 0.0));
    let at = |event: &PointerEvent| {
        let point = event.element_coordinates();
        (point.x, point.y)
    };
    let target = {
        let canvas = Rc::clone(canvas);
        move |(x, y): (f64, f64)| {
            let canvas = canvas.borrow();
            canvas.stage.target(&app.editor.peek(), &canvas.page_view()?, x, y, app.viewing.peek().aim)
        }
    };
    let down = use_callback({
        let target = target.clone();
        let canvas = Rc::clone(canvas);
        move |event: PointerEvent| {
            let here = at(&event);
            start.set(here);
            last.set(here);
            if let Some(element) = &canvas.borrow().element {
                // Without it, only moves outside the canvas are missed.
                let _ = element.set_pointer_capture(event.pointer_id());
            }
            let held = event.modifiers();
            let pans = held.shift() || event.trigger_button() != Some(MouseButton::Primary);
            let is_selected = target(here).is_some_and(|target| is_selected(app, &target));
            let select_more = held.ctrl() || held.meta();
            gesture.set(Some(Gesture::Press { select_more, pans, grabs: is_selected && !pans && !select_more }));
        }
    });
    let moved = use_callback({
        let canvas = Rc::clone(canvas);
        move |event: PointerEvent| {
            let Some(mut doing) = gesture() else { return };
            let (x, y) = at(&event);
            if let Gesture::Press { pans, grabs, .. } = doing {
                if (x - start().0).hypot(y - start().1) < 4.0 {
                    return;
                }
                doing = match (pans, grabs) {
                    (true, _) => Gesture::Pan,
                    (_, true) if app.change(|editor| editor.grab(app.viewing.peek().snap.tidy())).is_some() => {
                        Gesture::Drag
                    }
                    _ => Gesture::Turn,
                };
                gesture.set(Some(doing));
            }
            let (right, down) = (x - last().0, y - last().1);
            last.set((x, y));
            match doing {
                Gesture::Turn => look(app, |camera| camera.orbited(-right * 0.5, -down * 0.5)),
                Gesture::Pan => look(app, |camera| camera.panned(right, down)),
                Gesture::Drag => {
                    let Some(view) = canvas.borrow().page_view() else { return };
                    let way = view.frame.unproject(x, y) - view.frame.unproject(start().0, start().1);
                    let snap = app.viewing.peek().snap.steps().shift.to_f64();
                    let by = way.map(|value| Decimal::from_f64((value / snap).round() * snap).round_places(6));
                    app.change(|editor| editor.drag(&Placement::at(by)));
                }
                Gesture::Press { .. } => {}
            }
        }
    });
    let up = use_callback(move |event: PointerEvent| match gesture.replace(None) {
        Some(Gesture::Drag) => app.editor.with_mut(|editor| editor.release()),
        Some(Gesture::Press { select_more, .. }) => select(app, target(at(&event)), select_more),
        _ => {}
    });
    let wheel = use_callback({
        let canvas = Rc::clone(canvas);
        move |event: WheelEvent| {
            event.prevent_default();
            let Some(view) = canvas.borrow().page_view() else { return };
            let factor = (-event.delta().strip_units().y * 0.0012).exp();
            let point = event.element_coordinates();
            look(app, |camera| camera.zoomed(factor, &view.frame, point.x, point.y));
        }
    });
    PointerHandlers { down, moved, up, wheel }
}

/// Moves the camera.
fn look(mut app: App, change: impl FnOnce(Camera) -> Camera) {
    app.viewing.with_mut(|viewing| viewing.eye_mut().camera = change(viewing.eye().camera));
}

fn is_selected(app: App, target: &Target) -> bool {
    let editor = app.editor.peek();
    let Some(selection) = editor.part().map(|part| part.selection()) else { return false };
    match target {
        Target::Point(point) => keyed([*point]).keys().all(|key| selection.points.contains_key(key)),
        Target::Line(line) => selection.lines.contains(line),
        Target::Inside(line, at) => selection.inside.contains(&(*line, *at)),
    }
}

/// Selects what was pressed, or changes whether it is selected if `more` is held.
fn select(app: App, target: Option<Target>, more: bool) {
    let was_selected = target.is_some_and(|target| is_selected(app, &target));
    let mut selection = match app.editor.peek().part() {
        Some(part) if more => part.selection().clone(),
        Some(_) => Selection::default(),
        None => return,
    };
    match target {
        Some(Target::Point(point)) if was_selected && more => {
            for key in keyed([point]).keys() {
                selection.points.remove(key);
            }
        }
        Some(Target::Point(point)) => selection.points.extend(keyed([point])),
        Some(Target::Line(line)) if was_selected && more => drop(selection.lines.remove(&line)),
        Some(Target::Line(line)) => drop(selection.lines.insert(line)),
        Some(Target::Inside(line, at)) => drop(selection.inside.insert((line, at))),
        None => {}
    }
    app.change(|editor| editor.select(selection));
}

/// The tools for the hand.
#[component]
fn Dock() -> Element {
    let mut app = use_app();
    let chosen = use_viewing(|viewing| viewing.aim);
    let aims = [
        (Aim::Points, "point", "Select points"),
        (Aim::Edges, "line", "Select lines"),
        (Aim::Faces, "face", "Select faces"),
        (Aim::Subparts, "subpart", "Select subparts"),
    ];
    rsx! {
        div { class: "dock", role: "toolbar",
            for (aim, icon, name) in aims {
                button {
                    class: if chosen() == aim { "on" },
                    title: name,
                    aria_label: name,
                    aria_pressed: chosen() == aim,
                    onclick: move |_| {
                        app.viewing.with_mut(|viewing| {
                            viewing.aim = aim;
                            viewing.eye_mut().display.points = aim == Aim::Points;
                        });
                    },
                    Icon { name: icon }
                }
            }
        }
    }
}
