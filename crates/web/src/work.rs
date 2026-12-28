use std::cell::{Cell, RefCell};
use std::rc::Rc;

use dioxus::prelude::*;
use editor::{Job, JobResult, Work};
use wasm_bindgen::prelude::*;
use web_sys::{MessageEvent, Worker, WorkerOptions, WorkerType};

use crate::app::App;

/// Does packed work and packs the result. Both are JSON. `progress` is told about every hundredth.
pub fn do_packed(job: &str, progress: &js_sys::Function) -> Option<String> {
    let job: Job = serde_json::from_str(job).ok()?;
    let told = Cell::new(0.0);
    let tell = |now: f32| {
        if now - told.get() >= 0.01 {
            told.set(now);
            // The work goes on even if nobody listens.
            let _ = progress.call1(&JsValue::NULL, &now.into());
        }
    };
    serde_json::to_string(&job.run(&tell)).ok()
}

/// Hands work to a worker whenever a tool needs it, so that the page never waits. If something newer comes or nobody
/// wants the result any more, the old work is dropped, however long it would have taken.
pub fn use_worker(app: App) {
    let bench = use_hook(|| Rc::new(RefCell::new(Bench { app, spare: hire(), busy: None })));
    use_effect(move || {
        let editor = app.editor.read();
        let wanted = editor.wanted();
        if bench.borrow().busy.as_ref().map(|(work, _)| *work) == wanted {
            return;
        }
        bench.borrow_mut().stop();
        if let (Some(work), Some(job)) = (wanted, editor.job()) {
            Bench::start(&bench, work, &job);
        }
    });
}

struct Bench {
    app: App,
    /// A worker that is ready, so that nobody waits for one to start.
    spare: Option<Worker>,
    busy: Option<(Work, Worker)>,
}

impl Bench {
    /// Drops the work that is being done.
    fn stop(&mut self) {
        if let Some((_, worker)) = self.busy.take() {
            worker.terminate();
        }
    }

    fn start(bench: &Rc<RefCell<Self>>, work: Work, job: &Job) {
        let mut own = bench.borrow_mut();
        own.app.progress.set(0.0);
        let Some(worker) = own.spare.take().or_else(hire) else {
            own.app.say("This browser doesn't allow work in the background");
            return;
        };
        let answered = {
            let bench = Rc::clone(bench);
            Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
                let mut app = bench.borrow().app;
                if let Some(progress) = event.data().as_f64() {
                    return app.progress.set(progress);
                }
                {
                    let mut own = bench.borrow_mut();
                    own.spare = own.busy.take().map(|(_, worker)| worker);
                }
                let result = event.data().as_string().and_then(|text| serde_json::from_str::<JobResult>(&text).ok());
                match result {
                    Some(result) => drop(app.change(|editor| editor.answer(result))),
                    None => app.say("The tool failed"),
                }
            })
            // It ends with the worker.
            .into_js_value()
        };
        worker.set_onmessage(Some(answered.unchecked_ref()));
        if let Ok(packed) = serde_json::to_string(job) {
            // Texts can always be sent.
            let _ = worker.post_message(&packed.into());
        }
        own.busy = Some((work, worker));
        if own.spare.is_none() {
            own.spare = hire();
        }
    }
}

fn hire() -> Option<Worker> {
    let options = WorkerOptions::new();
    options.set_type(WorkerType::Module);
    Worker::new_with_options("worker.js", &options).ok()
}
