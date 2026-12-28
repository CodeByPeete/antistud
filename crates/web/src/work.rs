use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;
use editor::{Job, JobResult};
use wasm_bindgen::prelude::*;
use web_sys::{MessageEvent, Worker, WorkerOptions, WorkerType};

use crate::app::App;
use crate::device;

/// Does packed work and packs the result. Both are JSON.
pub fn do_packed(job: &str) -> Option<String> {
    let job: Job = serde_json::from_str(job).ok()?;
    serde_json::to_string(&job.run(&|_| {})).ok()
}

/// Hands work to a worker whenever a tool needs it, so that the page never waits. If something newer comes, the old
/// work is dropped, however long it would have taken.
pub fn use_worker(app: App) {
    let bench = use_hook(|| Rc::new(RefCell::new(Bench { app, spare: hire(), busy: None })));
    use_effect(move || {
        if let Some(job) = app.editor.read().job() {
            Bench::start(&bench, &job);
        }
    });
}

struct Bench {
    app: App,
    /// A worker that is ready, so that nobody waits for one to start.
    spare: Option<Worker>,
    busy: Option<Worker>,
}

impl Bench {
    fn start(bench: &Rc<RefCell<Self>>, job: &Job) {
        let mut own = bench.borrow_mut();
        if let Some(worker) = own.busy.take() {
            worker.terminate();
        }
        let Some(worker) = own.spare.take().or_else(hire) else {
            own.app.say("This browser doesn't allow work in the background");
            return;
        };
        let answered = {
            let bench = Rc::clone(bench);
            Closure::once_into_js(move |event: MessageEvent| {
                let app = bench.borrow().app;
                {
                    let mut own = bench.borrow_mut();
                    own.spare = own.busy.take();
                }
                let result = event.data().as_string().and_then(|text| serde_json::from_str::<JobResult>(&text).ok());
                match result {
                    Some(result) => drop(app.change(|editor| editor.answer(result))),
                    None => app.say("The tool failed"),
                }
            })
        };
        worker.set_onmessage(Some(answered.unchecked_ref()));
        if let Ok(packed) = serde_json::to_string(job) {
            // Texts can always be sent.
            let _ = worker.post_message(&packed.into());
        }
        own.busy = Some(worker);
        if own.spare.is_none() {
            own.spare = hire();
        }
    }
}

fn hire() -> Option<Worker> {
    let options = WorkerOptions::new();
    options.set_type(WorkerType::Module);
    Worker::new_with_options(&device::beside("worker.js"), &options).ok()
}
