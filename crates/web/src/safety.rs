//! The copy of everything that isn't saved, and saving by itself.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use dioxus::prelude::*;
use editor::{Home, Part, PartId, Problem, Safety, StoreError, Unsaved};
use ldraw::{Document, Kind, Layer};
use wasm_bindgen_futures::spawn_local;

use crate::app::App;
use crate::device::{self, hear};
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
    /// Copies of earlier windows whose parts are open again, so they go as soon as there are new ones.
    taken: Vec<String>,
    /// Since when something isn't saved.
    since: Option<f64>,
}

/// The keeper of this window.
pub type Shared = Rc<RefCell<Keeper>>;

/// The name that a window holds as long as it lives, so that others leave its copies alone.
pub fn lock(session: &str) -> String {
    format!("session {session}")
}

/// A name that no other window has.
pub fn new_session() -> String {
    format!("{:.0}-{:.0}", js_sys::Date::now(), js_sys::Math::random() * 1e9)
}

/// Keeps copies of every change, and saves by itself if the user wants that. No clock runs for it: it looks whenever
/// something changes and when the user turns to something else. Then it also looks what other programs did.
pub fn use_safety(app: App) {
    let keeper = use_hook(|| {
        let keeper = app.keeper.peek().clone();
        for (event, rereads) in [("focus", false), ("fileschanged", true)] {
            hear(event, move |_: web_sys::Event| spawn_local(async move { drop(app.synchronise(rereads).await) }));
        }
        if !app.is_second {
            spawn_local(begin(app, Rc::clone(&keeper)));
            listen(app, &keeper);
        }
        keeper
    });
    use_effect(move || {
        if app.is_second {
            return;
        }
        let has_unsaved = app.editor.read().changed().next().is_some();
        let (now, minutes) = (js_sys::Date::now(), f64::from(app.settings.peek().autosave));
        let is_due = {
            let mut keeper = keeper.borrow_mut();
            keeper.is_behind = true;
            let is_due = minutes > 0.0 && keeper.since.is_some_and(|since| now - since > minutes * MINUTE);
            // Whoever doesn't want to answer now is asked again only after the same time.
            keeper.since = has_unsaved.then_some(keeper.since.filter(|_| !is_due).unwrap_or(now));
            is_due
        };
        keep(app, &keeper);
        if is_due {
            autosave(app);
        }
    });
}

async fn begin(app: App, keeper: Shared) {
    let session = app.session.peek().clone();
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
                keeper.borrow_mut().is_behind = true;
                break;
            }
            let taken = std::mem::take(&mut keeper.borrow_mut().taken);
            for copy in taken {
                // What stays is offered again.
                let _ = Safety::discard(&folder, &copy).await;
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
        let named = editor.changed().filter(|part| !part.is_draft() && part.home().layer != Layer::Official);
        named.map(Part::id).collect()
    };
    if !parts.is_empty() {
        spawn_local(async move {
            app.save(parts).await;
        });
    }
}

/// Hears when the user turns to something else or leaves.
fn listen(app: App, keeper: &Shared) {
    hear("blur", move |_: web_sys::Event| {
        if app.settings.peek().autosave > 0 {
            autosave(app);
        }
    });
    let keeper = Rc::clone(keeper);
    // A copy that isn't written yet, or can't be, is the only thing that gets lost.
    hear("beforeunload", move |event: web_sys::Event| {
        let is_safe = keeper.borrow().safety.is_some() && !keeper.borrow().is_behind;
        if !is_safe && !app.editor.peek().unsaved().is_empty() {
            event.prevent_default();
        }
    });
}

/// Offers what earlier windows left behind.
pub async fn offer(app: App) {
    let Ok(folder) = Folder::own(PLACE).await else { return };
    let offered = offer_from(app, &folder).await;
    app.report(offered.map_err(|error| format!("What wasn't saved the last time can't be read: {error}")));
}

async fn offer_from(app: App, folder: &Folder) -> Result<(), StoreError> {
    let held = device::held().await.unwrap_or_default();
    let current = app.editor.peek().project.clone();
    // Those of the project that is open come first.
    let mut projects: BTreeMap<(bool, String), Vec<(String, Unsaved)>> = BTreeMap::new();
    for (copy, part) in Safety::rescue(folder, |session| held.contains(&lock(session))).await? {
        let is_elsewhere =
            part.as_ref().is_some_and(|part| part.home.layer == Layer::Project && part.project != current);
        match part {
            // It may have been saved right before the end.
            Some(part) if is_elsewhere || read(app, &part.home).await.as_ref() != Some(&part.document) => {
                let project = if is_elsewhere { part.project.clone() } else { current.clone() };
                projects.entry((is_elsewhere, project)).or_default().push((copy, part));
            }
            _ => Safety::discard(folder, &copy).await?,
        }
    }
    for ((is_elsewhere, project), parts) in projects {
        let names: Vec<&str> = parts.iter().map(|(_, part)| part.home.name()).collect();
        let place = if is_elsewhere { format!(" in the project {project}") } else { String::new() };
        let text = format!("Changes to {}{place} are still here.", names.join(", "));
        match app.ask("Not saved the last time", text, &["Bring them back", "Throw them away"]).await {
            Some(0) => {
                if is_elsewhere {
                    app.switch_project(project.clone()).await;
                }
                for (copy, part) in parts {
                    if app.editor.peek().project == project && app.report(bring_back(app, part).await).is_some() {
                        app.keeper.peek().borrow_mut().taken.push(copy);
                    }
                }
            }
            Some(_) => {
                for (copy, _) in parts {
                    Safety::discard(folder, &copy).await?;
                }
            }
            // They are offered again the next time.
            None => {}
        }
    }
    let keeper = app.keeper.peek().clone();
    keeper.borrow_mut().is_behind = true;
    keep(app, &keeper);
    Ok(())
}

/// What the file of a part says now.
async fn read(app: App, home: &Home) -> Option<Document> {
    let shelves = app.shelves.peek().clone();
    Some(Document::read(&shelves.read(&home.key()).await.ok()?))
}

async fn bring_back(mut app: App, part: Unsaved) -> Result<(), Problem> {
    let Unsaved { home, document, .. } = part;
    let there = read(app, &home).await;
    let mut editor = app.editor.write();
    match there {
        // Two windows had it.
        _ if editor.find_open(&home.key()).is_some() => Err(Problem::NameTaken(home.name().to_owned())),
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
    }
}
