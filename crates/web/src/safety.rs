//! The copy of everything that isn't saved, and saving by itself.

use std::cell::RefCell;
use std::rc::Rc;

use dioxus::prelude::*;
use editor::{Home, Part, PartId, Rescued, Safety, Store, StoreError, sessions};
use ldraw::{Document, Kind, Layer};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_futures::spawn_local;

use crate::app::App;
use crate::device;
use crate::files::remembered_file;
use crate::folder::Folder;

/// Where the browser's own storage has the copies, in a folder for each window.
const PLACE: &str = "safety";
const MINUTE: f64 = 60_000.0;

/// Writes copies whenever something has changed. While it writes, further changes gather.
#[derive(Default)]
pub struct Keeper {
    /// Nothing until it is ready, and while it writes.
    safety: Option<(Safety, Folder)>,
    /// Whether something has changed since it wrote.
    is_behind: bool,
    /// What earlier windows left behind and is open again, so it goes as soon as there are new copies.
    taken: Vec<String>,
    /// Since when something isn't saved.
    since: Option<f64>,
}

/// The keeper of this window.
pub type Shared = Rc<RefCell<Keeper>>;

/// The name that a window holds as long as it lives, so that others leave its copies alone.
fn lock(session: &str) -> String {
    format!("session {session}")
}

/// Keeps copies of every change, and saves by itself if the user wants that. No clock runs for it: it looks whenever
/// something changes and when the user turns to something else.
pub fn use_safety(app: App) {
    let keeper = use_hook(|| {
        let keeper = app.keeper.peek().clone();
        spawn_local(begin(app, Rc::clone(&keeper)));
        listen(app, &keeper);
        keeper
    });
    use_effect(move || {
        let has_unsaved = app.editor.read().parts().iter().any(|part| part.is_changed() && !part.is_untouched());
        {
            let mut keeper = keeper.borrow_mut();
            keeper.is_behind = true;
            keeper.since = if has_unsaved { keeper.since.or_else(|| Some(js_sys::Date::now())) } else { None };
        }
        keep(app, &keeper);
        let minutes = f64::from(app.settings.peek().autosave);
        let since = keeper.borrow().since;
        if minutes > 0.0 && since.is_some_and(|since| js_sys::Date::now() - since > minutes * MINUTE) {
            autosave(app);
        }
    });
}

async fn begin(app: App, keeper: Shared) {
    let session = format!("{:.0}-{:.0}", js_sys::Date::now(), js_sys::Math::random() * 1e9);
    // Without locks two windows could offer each other's parts, but nothing gets lost.
    let _ = device::hold(&lock(&session)).await;
    match Folder::own(PLACE).await {
        Ok(folder) => keeper.borrow_mut().safety = Some((Safety::new(session), folder)),
        Err(error) => return app.fail(format!("Changes that aren't saved are lost when the page closes: {error}")),
    }
    keep(app, &keeper);
}

fn keep(app: App, keeper: &Shared) {
    if !keeper.borrow().is_behind {
        return;
    }
    let Some((mut safety, folder)) = keeper.borrow_mut().safety.take() else { return };
    let keeper = Rc::clone(keeper);
    spawn_local(async move {
        while std::mem::take(&mut keeper.borrow_mut().is_behind) {
            let unsaved = app.editor.peek().unsaved();
            if let Err(error) = safety.keep(&unsaved, &folder).await {
                app.fail(format!("There is no copy of what isn't saved: {error}"));
                break;
            }
            let taken = std::mem::take(&mut keeper.borrow_mut().taken);
            for session in taken {
                // What stays is offered again.
                let _ = Safety::discard(&folder, &session).await;
            }
        }
        keeper.borrow_mut().safety = Some((safety, folder));
    });
}

/// Saves every part that has a file already, as "Save everything" does. Drafts have no name that somebody chose.
fn autosave(app: App) {
    if app.review.peek().is_some() || app.overlay.peek().is_some() {
        return;
    }
    let parts: Vec<PartId> = {
        let editor = app.editor.peek();
        let changed = editor.parts().iter().filter(|part| part.is_changed() && !part.is_untouched());
        changed.filter(|part| !part.is_draft() && part.home().layer != Layer::Official).map(Part::id).collect()
    };
    if !parts.is_empty() {
        spawn_local(async move {
            app.save(parts).await;
        });
    }
}

/// Hears when the user turns to something else, comes back or leaves.
fn listen(app: App, keeper: &Shared) {
    let Some(window) = web_sys::window() else { return };
    let hear = |name: &str, act: Box<dyn Fn(web_sys::Event)>| {
        let act = Closure::<dyn Fn(web_sys::Event)>::wrap(act).into_js_value();
        // It only fails for things that are no functions.
        let _ = window.add_event_listener_with_callback(name, act.unchecked_ref());
    };
    hear("focus", Box::new(move |_| spawn_local(app.synchronise(false))));
    hear(
        "blur",
        Box::new(move |_| {
            if app.settings.peek().autosave > 0 {
                autosave(app);
            }
        }),
    );
    let keeper = Rc::clone(keeper);
    // A copy that isn't written yet, or can't be, is the only thing that gets lost.
    hear(
        "beforeunload",
        Box::new(move |event| {
            let is_safe = keeper.borrow().safety.is_some() && !keeper.borrow().is_behind;
            if !is_safe && !app.editor.peek().unsaved().is_empty() {
                event.prevent_default();
            }
        }),
    );
}

/// Offers what earlier windows left behind.
pub async fn offer(app: App) {
    let Ok(folder) = Folder::own(PLACE).await else { return };
    if let Err(error) = offer_from(app, &folder).await {
        app.fail(format!("What wasn't saved the last time can't be read: {error}"));
    }
}

async fn offer_from(app: App, folder: &Folder) -> Result<(), StoreError> {
    let held = device::held().await.map(|names| device::texts(&names)).unwrap_or_default();
    let mut left = sessions(&folder.list().await?);
    left.retain(|session| !held.contains(&lock(session)));
    let mut found: Vec<(Rescued, Option<Document>)> = Vec::new();
    for session in &left {
        for rescued in Safety::rescue(folder, session).await? {
            let there = read(app, &rescued.home).await;
            // It may have been saved right before the end.
            if there.as_ref() != Some(&rescued.document) {
                found.push((rescued, there));
            }
        }
    }
    if !found.is_empty() {
        let names: Vec<&str> = found.iter().map(|(rescued, _)| rescued.home.name()).collect();
        let text = format!("Changes to {} are still here.", names.join(", "));
        match app.ask("Not saved the last time", text, &["Bring them back", "Throw them away"]).await {
            Some(0) => found.into_iter().for_each(|(rescued, there)| bring_back(app, rescued, there)),
            Some(_) => {}
            // They are offered again the next time.
            None => return Ok(()),
        }
    }
    let keeper = app.keeper.peek().clone();
    keeper.borrow_mut().taken.extend(left);
    keeper.borrow_mut().is_behind = true;
    keep(app, &keeper);
    Ok(())
}

/// What the file of a rescued part says now.
async fn read(app: App, home: &Home) -> Option<Document> {
    if home.layer == Layer::Beside {
        let handle = remembered_file(&home.path).await?;
        let picked = app.picked.peek().clone();
        picked.put(&home.path, handle);
        app.shelves.clone().write().note_written(home);
    }
    let shelves = app.shelves.peek().clone();
    Some(Document::read(&shelves.read(&home.key()).await.ok()?))
}

fn bring_back(mut app: App, rescued: Rescued, there: Option<Document>) {
    let Rescued { home, document, .. } = rescued;
    let mut editor = app.editor.write();
    let result = match there {
        Some(there) => {
            let part = editor.open_at(home, there);
            editor.replace(part, &document)
        }
        None => {
            // Without its file it is a new part. One that was alone somewhere goes into the project.
            let home =
                if home.layer == Layer::Beside { Home::new(Layer::Project, Kind::Part, home.name()) } else { home };
            editor.create(home, document).map(drop)
        }
    };
    drop(editor);
    if let Err(problem) = result {
        app.fail(problem);
    }
}
