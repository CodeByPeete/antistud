use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::Poll;

use viewport::{Area, Camera, Frame, Picture, Renderer, Screen, Shot, SurfaceTarget, View, Viewpoint, between, border};

use dioxus::prelude::*;
use editor::{Appearance, Display, Hand, Hint, Stage, Stages, Theme, Viewing};
use futures_channel::oneshot;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen::{Clamped, JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;
use web_sys::{CanvasRenderingContext2d, Element as Node, HtmlCanvasElement, ImageData};

use crate::app::App;
use crate::library;

/// Where all views are drawn. Every copy is the same canvas.
#[derive(Clone, Copy)]
pub struct Canvas {
    pub app: App,
    /// The room for all views, in pixels of the page.
    pub room: Signal<Area>,
    /// Where the pointer is in that room, if it is there.
    pub pointer: Signal<Option<[f64; 2]>>,
    /// Which pointer was there last.
    pub pointer_id: CopyValue<i32>,
    /// What the hand does that can be seen.
    pub deed: Signal<Doing>,
    /// What a press would select now, and in which view.
    pub hint: Signal<Option<(usize, Hint)>>,
    /// Goes up whenever the pictures of the parts were made again.
    made: Signal<u32>,
    /// What presses and movements of the pointer mean.
    pub hand: CopyValue<Hand>,
    inner: CopyValue<Inner>,
}

/// What the hand does that can be seen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doing {
    /// Whether it holds or draws something.
    pub is_busy: bool,
    /// The rectangle around what will be selected.
    pub band: Option<Area>,
    /// How far something was moved, and where the pointer is.
    pub motion: Option<(String, [f64; 2])>,
}

/// What is needed to draw.
#[derive(Default)]
struct Inner {
    graphics: Option<(Renderer, Screen)>,
    stages: Stages,
    /// Whether the scenes have to be made again.
    is_stale: bool,
    /// What was to be shown of the parts when they were made.
    made_for: Vec<Display>,
    /// Whether all files are there that the parts use.
    is_complete: bool,
    /// Whether a frame is asked for already.
    is_waiting: bool,
    /// Where each view looked from in the last picture, and the turn to another direction that it is in.
    seen: Vec<Seen>,
    /// When the last picture was made, in milliseconds.
    last: f64,
    /// Small pictures that are wanted as well.
    samples: Vec<Sample>,
    /// Whether they are drawn but not on the page yet, which may need more drawing.
    is_reading: bool,
}

/// What a view showed last.
#[derive(Clone, Copy)]
struct Seen {
    camera: Camera,
    turn: Option<Turn>,
}

/// A turn from one direction to another, which takes a moment.
#[derive(Clone, Copy)]
struct Turn {
    from: Camera,
    /// When it began, in milliseconds.
    start: Option<f64>,
}

/// A small picture of the part that is worked on, seen like the view that was used last.
#[derive(Clone)]
pub struct Sample {
    /// Where it goes.
    pub canvas: HtmlCanvasElement,
    /// How the part looks in it.
    pub viewing: Viewing,
}

/// How often the graphics chip may go away before the page gives up.
const MOST_LOSSES: usize = 10;
/// How long a turn to another direction takes, in milliseconds.
const TURN: f64 = 220.0;
/// How fast the picture moves while the pointer rests at a border, in pixels per millisecond.
const DRIFT: f64 = 0.2;
/// The longest time between two pictures that still counts as movement, in milliseconds.
const LONGEST_FRAME: f64 = 50.0;

/// Asks the browser whether something is so, in the words of a media query.
fn matches(query: &str) -> bool {
    web_sys::window().and_then(|window| window.match_media(query).ok()?).is_some_and(|query| query.matches())
}

const DARK: &str = "(prefers-color-scheme: dark)";

/// Which of [`Viewing::themes`] fits the page as it is now.
pub fn theme_in_use(app: App) -> usize {
    let is_dark = match app.settings.peek().appearance {
        Appearance::System => matches(DARK),
        Appearance::Light => false,
        Appearance::Dark | Appearance::Dracula => true,
    };
    usize::from(is_dark)
}

/// The colours for the page as it is now.
fn theme(app: App) -> Theme {
    app.viewing.peek().themes[theme_in_use(app)]
}

/// How many points of a drawing there are for one of the page.
pub fn density(app: App) -> f64 {
    web_sys::window().map_or(1.0, |window| window.device_pixel_ratio()) * app.settings.peek().sharpness
}

/// Small pictures of files in a frame that is measured in points of the drawing.
pub fn small_view(app: App, frame: Frame) -> View {
    let mut view = Stage::default().view(frame, 0, &Viewing::default(), &theme(app));
    view.look.density = density(app) as f32;
    view
}

/// Gets the graphics chip ready, and again whenever it went away, for example because the machine slept.
pub fn keep_graphics(mut app: App, element: HtmlCanvasElement, take: impl Fn(Option<(Renderer, Screen)>) + 'static) {
    // The browser gives WebGL back only to pages that want it.
    let want = Closure::<dyn Fn(web_sys::Event)>::new(|event: web_sys::Event| event.prevent_default()).into_js_value();
    // It only fails for things that are no functions.
    let _ = element.add_event_listener_with_callback("webglcontextlost", want.unchecked_ref());
    // It ends with the canvas.
    spawn(async move {
        for _ in 0..MOST_LOSSES {
            let mut returned = webgl_returned(&element);
            match Renderer::for_screen(SurfaceTarget::Canvas(element.clone())).await {
                Ok((renderer, screen, mut lost)) => {
                    take(Some((renderer, screen)));
                    let either = poll_fn(|context| match Pin::new(&mut lost).poll(context) {
                        Poll::Pending => Pin::new(&mut returned).poll(context),
                        ready => ready,
                    });
                    if either.await.is_err() {
                        return;
                    }
                    take(None);
                }
                Err(error) => {
                    app.is_blind.set(true);
                    return app.fail(format!("This browser offers no graphics chip to draw with: {error}"));
                }
            }
        }
        app.fail("The graphics chip keeps failing. Reload the page to try again.");
    });
}

/// Answers when the browser gives a canvas the WebGL context back that it took away. Only the canvas tells that; with
/// WebGPU the chip does, see [`Renderer::for_screen`].
fn webgl_returned(element: &HtmlCanvasElement) -> oneshot::Receiver<()> {
    let (tell, told) = oneshot::channel();
    let hear = Closure::once_into_js(move || {
        // Nobody may be waiting for it.
        let _ = tell.send(());
    });
    let once = web_sys::AddEventListenerOptions::new();
    once.set_once(true);
    let _ = element.add_event_listener_with_callback_and_add_event_listener_options(
        "webglcontextrestored",
        hear.unchecked_ref(),
        &once,
    );
    told
}

/// Does something right before the browser draws the page the next time. It gets the time in milliseconds.
pub fn next_frame(act: impl FnOnce(f64) + 'static) {
    if let Some(window) = web_sys::window() {
        // It only fails for things that are no functions.
        let _ = window.request_animation_frame(Closure::once_into_js(act).unchecked_ref());
    }
}

impl Canvas {
    /// Makes the canvas for the components below this one, and draws it whenever something changes.
    pub fn provide(app: App) -> Self {
        let canvas = use_context_provider(|| Self {
            app,
            room: Signal::new(Area::default()),
            pointer: Signal::new(None),
            pointer_id: CopyValue::default(),
            deed: Signal::new(Doing::default()),
            hint: Signal::new(None),
            made: Signal::new(0),
            hand: CopyValue::default(),
            inner: CopyValue::new(Inner { is_stale: true, ..Inner::default() }),
        });
        let mut hint = canvas.hint;
        use_effect(move || {
            drop(app.editor.read());
            hint.set(None);
        });
        let look = crate::app::use_viewing(|viewing| {
            let eyes = viewing.eyes.iter().map(|eye| (eye.display.clone(), eye.part));
            (viewing.main, eyes.collect::<Vec<_>>())
        });
        use_effect(move || {
            drop((app.editor.read(), look.read()));
            canvas.inner.write_unchecked().is_stale = true;
            canvas.redraw();
        });
        use_effect(move || {
            drop((app.settings.read(), app.viewing.read(), canvas.room.read(), canvas.pointer.read()));
            canvas.redraw();
        });
        use_hook(|| {
            canvas.hear_keys();
            let redraw = Closure::<dyn Fn()>::new(move || canvas.redraw()).into_js_value();
            if let Some(dark) = web_sys::window().and_then(|window| window.match_media(DARK).ok()?) {
                // It only fails for things that are no functions.
                let _ = dark.add_event_listener_with_callback("change", redraw.unchecked_ref());
            }
        });
        canvas
    }

    /// Takes the element on the page, as soon as it is there.
    pub fn mount(&self, event: &Event<MountedData>) {
        let Some(element) = event.downcast::<Node>().and_then(|node| node.dyn_ref::<HtmlCanvasElement>()) else {
            return;
        };
        let canvas = *self;
        keep_graphics(self.app, element.clone(), move |graphics| {
            canvas.inner.write_unchecked().graphics = graphics;
            canvas.redraw();
        });
    }

    /// Notes how much room there is.
    pub fn resize(&self, area: Area) {
        let mut room = self.room;
        room.set(area);
    }

    /// Draws soon, together with everything else that happens until then.
    pub fn redraw(&self) {
        if std::mem::replace(&mut self.inner.write_unchecked().is_waiting, true) {
            return;
        }
        let canvas = *self;
        next_frame(move |now| canvas.draw(now));
    }

    /// Draws these small pictures with the next picture.
    pub fn sample(&self, samples: Vec<Sample>) {
        let mut inner = self.inner.write_unchecked();
        // The last wish for a place counts.
        inner.samples.retain(|before| samples.iter().all(|sample| sample.canvas != before.canvas));
        inner.samples.extend(samples);
        // They may show what no view does.
        inner.is_stale |= inner.samples.iter().any(|sample| !inner.made_for.contains(&sample.viewing.eye().display));
        drop(inner);
        self.redraw();
    }

    /// Uses what is in the views, for example to find what is under the pointer.
    pub fn with_stages<T>(&self, then: impl FnOnce(&Stages) -> T) -> T {
        then(&self.inner.read().stages)
    }

    /// How wide, high and deep the part is that is worked on.
    pub fn size(&self) -> Option<[f64; 3]> {
        self.made.read();
        self.with_stages(|stages| stages.get(self.app.editor.peek().part()?.id())?.size())
    }

    fn draw(&self, now: f64) {
        let mut inner = self.inner.write_unchecked();
        let inner = &mut *inner;
        inner.is_waiting = false;
        let room = *self.room.peek();
        let ratio = density(self.app);
        if room.width * room.height <= 0.0 {
            return;
        }
        if std::mem::take(&mut inner.is_stale) {
            self.refresh(inner);
        }
        if inner.is_complete {
            self.fit(&inner.stages, room);
        }
        let passed = (now - std::mem::replace(&mut inner.last, now)).min(LONGEST_FRAME);
        let is_drifting = self.drift(room, passed);
        let viewing = self.app.viewing.peek();
        let theme = theme(self.app);
        inner.seen.truncate(viewing.eyes.len());
        let mut is_turning = false;
        let frames: Vec<_> = viewing
            .frames(room)
            .into_iter()
            .map(|(eye, frame)| {
                let camera = inner.seen(eye, frame.camera, now);
                is_turning |= camera != frame.camera;
                (eye, scaled(Frame { camera, ..frame }, ratio))
            })
            .collect();
        inner.stages.look_around(&viewing, &frames);
        let shown = frames.into_iter().filter_map(|(eye, frame)| inner.stages.show(&viewing, &theme, eye, frame));
        let mut shown: Vec<_> = shown.collect();
        shown.iter_mut().for_each(|shown| shown.view.look.density = ratio as f32);
        let size = [room.width * ratio, room.height * ratio].map(|size| size.round() as u32);
        let Some((renderer, screen)) = &mut inner.graphics else { return };
        let stage = viewing.eye().part.and_then(|part| inner.stages.get(part)).filter(|_| !inner.samples.is_empty());
        if let Some(stage) = stage {
            let (size, places) = sheet(&inner.samples, stage, viewing.eye().camera, &theme, ratio as f32);
            inner.samples.clear();
            let shots: Vec<_> = places.iter().map(|(_, view)| Shot { scene: stage.scene(), view }).collect();
            let picture = renderer.picture(size, &shots);
            let places: Vec<_> = places.into_iter().map(|(canvas, view)| (canvas, view.frame.area)).collect();
            inner.is_reading = true;
            let canvas = *self;
            spawn_local(async move {
                let picture = picture.await;
                canvas.inner.write_unchecked().is_reading = false;
                let Some(picture) = picture else { return };
                if let Err(error) = cut(&picture, &places) {
                    tracing::warn!(?error, "no small pictures");
                }
            });
        }
        let shots: Vec<_> = shown.iter().map(|shown| Shot { scene: shown.stage.scene(), view: &shown.view }).collect();
        let is_shown = renderer.show(screen, size, &shots);
        if is_turning || is_drifting || inner.is_reading || !is_shown {
            let canvas = *self;
            spawn_local(async move { canvas.redraw() });
        }
    }

    /// Moves the picture of the view that was used last while the pointer rests at one of its borders. Answers whether
    /// it does.
    fn drift(&self, room: Area, passed: f64) -> bool {
        let mut app = self.app;
        let viewing = app.viewing.peek();
        if !viewing.mouse.scrolls_at_borders || self.deed.peek().is_busy {
            return false;
        }
        let eye = viewing.active;
        let frame = viewing.frames(room).into_iter().find_map(|(at, frame)| (at == eye).then_some(frame));
        let direction = frame
            .zip(*self.pointer.peek())
            .and_then(|(Frame { area, .. }, [x, y])| border(area, [x - area.x, y - area.y]));
        let Some(([right, down], Frame { camera, .. })) = direction.zip(frame) else { return false };
        drop(viewing);
        let camera = camera.panned(-right * DRIFT * passed, -down * DRIFT * passed);
        app.viewing.with_mut(|viewing| viewing.look(eye, camera));
        true
    }

    /// Makes the scenes again. Parts are only fitted into their views once all of their files are there.
    fn refresh(&self, inner: &mut Inner) {
        let mut viewing = self.app.viewing.peek().clone();
        viewing.eyes.extend(inner.samples.iter().map(|sample| sample.viewing.eye().clone()));
        inner.made_for = viewing.eyes.iter().map(|eye| eye.display.clone()).collect();
        let missing = inner.stages.refresh(&self.app.editor.peek(), &viewing);
        inner.is_complete = missing.is_empty();
        let mut made = self.made;
        spawn_local(async move { made += 1 });
        library::load(self.app, missing);
    }

    /// Fits the parts into the views that need it.
    fn fit(&self, stages: &Stages, room: Area) {
        let mut app = self.app;
        let fitting = stages.fitting(&app.viewing.peek(), room);
        if !fitting.is_empty() {
            app.viewing.with_mut(|viewing| {
                fitting.into_iter().for_each(|(eye, camera, area)| viewing.fit(eye, camera, area));
            });
        }
    }
}

impl Inner {
    /// Where a view looks from now. A turn to a direction with a name takes a moment, so that one sees what turned.
    fn seen(&mut self, eye: usize, wanted: Camera, now: f64) -> Camera {
        while self.seen.len() <= eye {
            self.seen.push(Seen { camera: wanted, turn: None });
        }
        let seen = &mut self.seen[eye];
        let is_other = seen.turn.is_none() && seen.camera.orientation != wanted.orientation;
        if is_other && Viewpoint::of(&wanted).is_some() && !matches("(prefers-reduced-motion: reduce)") {
            seen.turn = Some(Turn { from: seen.camera, start: None });
        }
        seen.camera = match &mut seen.turn {
            Some(turn) => {
                let part = ((now - *turn.start.get_or_insert(now)) / TURN).clamp(0.0, 1.0);
                let camera = between(&turn.from, &wanted, 1.0 - (1.0 - part).powi(3));
                if part >= 1.0 {
                    seen.turn = None;
                }
                camera
            }
            None => wanted,
        };
        seen.camera
    }
}

/// The same in pixels of the screen instead of those of the page.
fn scaled(Frame { camera, area }: Frame, ratio: f64) -> Frame {
    Frame {
        camera: Camera { scale: camera.scale * ratio, ..camera },
        area: Area { x: area.x * ratio, y: area.y * ratio, width: area.width * ratio, height: area.height * ratio },
    }
}

/// How many small pictures stand side by side in a [`sheet`].
const COLUMNS: u32 = 4;

/// Small pictures of the same size in one picture: its size, and what goes where.
fn sheet(
    samples: &[Sample],
    stage: &Stage,
    camera: Camera,
    theme: &Theme,
    density: f32,
) -> ([u32; 2], Vec<(HtmlCanvasElement, View)>) {
    let [wide, high] = samples.first().map_or([0; 2], |Sample { canvas, .. }| [canvas.width(), canvas.height()]);
    let place = |(at, Sample { canvas, viewing }): (u32, &Sample)| {
        let [x, y, width, height] = [at % COLUMNS * wide, at / COLUMNS * high, wide, high].map(f64::from);
        let camera = stage.fitting(camera, width, height);
        let frame = Frame { camera, area: Area { x, y, width, height } };
        let mut view = stage.view(frame, viewing.active, viewing, theme);
        view.look.density = density;
        (canvas.clone(), view)
    };
    let rows = (samples.len() as u32).div_ceil(COLUMNS);
    ([COLUMNS * wide, rows * high], (0..).zip(samples).map(place).collect())
}

/// Cuts a sheet into the canvases of its small pictures.
fn cut(sheet: &Picture, places: &[(HtmlCanvasElement, Area)]) -> Result<(), JsValue> {
    let pixels: Vec<u8> = sheet.straight().collect();
    let image = ImageData::new_with_u8_clamped_array_and_sh(Clamped(&pixels), sheet.width, sheet.height)?;
    for (canvas, Area { x, y, width, height }) in places {
        let context = canvas.get_context("2d")?.and_then(|context| context.dyn_into::<CanvasRenderingContext2d>().ok());
        let Some(context) = context else { continue };
        let put = CanvasRenderingContext2d::put_image_data_with_dirty_x_and_dirty_y_and_dirty_width_and_dirty_height;
        put(&context, &image, -x, -y, *x, *y, *width, *height)?;
    }
    Ok(())
}
