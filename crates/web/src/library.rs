//! The parts library that comes with the page.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use dioxus::prelude::{ReadableExt, WritableExt};
use editor::{Packs, Shelf, Store, StoreError, all};
use js_sys::Array;
use ldraw::{FileKey, Layer, Palette};
use wasm_bindgen_futures::spawn_local;

use crate::app::App;
use crate::device::{self, Chosen, failure};
use crate::folder::{Folder, PACKS, Place, Site};
use crate::projects::{library_name, remembered_folder};
use crate::settings::{read_text, write_text};

/// The colours of the library.
const COLOURS: &str = "LDConfig.ldr";
/// The list of packs that were whole the last time.
const KNOWN: &str = "packs";
/// So many blocks are fetched at once.
const MANY: usize = 16;

/// Opens the packs for all layers that have no folder of the user.
pub async fn open(app: App) {
    let stored = read_text(KNOWN);
    let newest = Site.read("packs.json").await.map(|list| String::from_utf8_lossy(&list).into_owned());
    let mut result = newest.as_ref().map(drop).map_err(Clone::clone);
    // A newer library counts only once it is there. Until then, and without a net, it is the one from the last time.
    for list in newest.into_iter().chain(stored) {
        result = open_all(app, &list).await;
        if result.is_ok() {
            write_text(KNOWN, &list);
            break;
        }
    }
    match result {
        Ok(()) => use_colours(app).await,
        Err(error) => app.fail(format!("The parts library is missing: {error}")),
    }
}

async fn open_all(mut app: App, list: &str) -> Result<(), StoreError> {
    let shelves: Vec<Shelf> = serde_json::from_str(list).map_err(|_| StoreError::Damaged("packs.json".into()))?;
    let site = Rc::new(Site);
    let mut wanted = Vec::new();
    for shelf in &shelves {
        if remembered_folder(library_name(shelf.layer)).await.is_none() {
            wanted.push(shelf);
        }
    }
    let opened = all(wanted.iter().map(async |shelf| Packs::open(Rc::clone(&site), &shelf.folder).await)).await;
    let opened: Vec<Packs<Site>> = opened.into_iter().collect::<Result<_, _>>()?;
    for (shelf, packs) in wanted.iter().zip(opened) {
        let paths = packs.list().await?;
        app.editor.write().update_library(|library| {
            for file in packs.pack().files() {
                let key = FileKey::new(shelf.layer, &file.path);
                // An own file of that name is in front of it.
                if library.title(&key).is_none() {
                    library.list_titled(key, file.title.clone());
                }
            }
        });
        app.shelves.write().put(shelf.layer, &Rc::new(Place::Packs(packs)), false, paths);
    }
    let kept = shelves.iter().map(|shelf| format!("{PACKS}/{}/", shelf.folder));
    let kept: Array = kept.map(wasm_bindgen::JsValue::from).collect();
    // Old files only take space.
    let _ = device::keep_only(kept).await;
    Ok(())
}

/// Reads the colours: those the user chose, or else those of the library.
pub async fn use_colours(mut app: App) {
    let own = match Folder::own("").await {
        Ok(folder) => folder.read(COLOURS).await,
        Err(error) => Err(error),
    };
    let shelves = app.shelves.peek().clone();
    let colours = match own {
        Ok(colours) => Ok(colours),
        Err(_) => shelves.read(&FileKey::new(Layer::Official, COLOURS)).await,
    };
    match colours {
        Ok(colours) => app.editor.write().set_palette(Palette::read(&String::from_utf8_lossy(&colours))),
        Err(error) => app.fail(format!("The colours are missing: {error}")),
    }
}

thread_local! {
    /// Files that are on their way.
    static ASKED: RefCell<BTreeSet<FileKey>> = const { RefCell::new(BTreeSet::new()) };
}

/// Brings files into the editor with everything they need, all at once.
pub fn load(app: App, files: BTreeSet<FileKey>) {
    let new: BTreeSet<FileKey> =
        ASKED.with_borrow_mut(|asked| files.into_iter().filter(|file| asked.insert(file.clone())).collect());
    if new.is_empty() {
        return;
    }
    spawn_local(async move {
        let mut app = app;
        let (shelves, library) = (app.shelves.peek().clone(), app.editor.peek().library().clone());
        let loaded = shelves.load(&library, new.clone()).await;
        app.editor.write().update_library(|library| library.complete(loaded));
        ASKED.with_borrow_mut(|asked| asked.retain(|file| !new.contains(file)));
    });
}

impl App {
    /// Lets the user choose a file with the definitions of all colours.
    pub async fn choose_colours(self) {
        let chosen = match device::pick(".ldr", false).await {
            Ok(files) => Chosen::read(&files).unwrap_or_default(),
            Err(error) => return self.fail(failure(&error)),
        };
        let Some(file) = chosen.into_iter().next() else { return };
        let count = Palette::read(&String::from_utf8_lossy(&file.content)).iter().count();
        if count == 0 {
            return self.fail(format!("There are no colours in {}", file.name));
        }
        let stored = match Folder::own("").await {
            Ok(folder) => folder.write(COLOURS, &file.content).await,
            Err(error) => Err(error),
        };
        if let Err(error) = stored {
            return self.fail(error);
        }
        use_colours(self).await;
        self.say(format!("{count} colours of {} are in use", file.name));
    }

    /// Uses the colours of the library again.
    pub async fn usual_colours(self) {
        if let Ok(folder) = Folder::own("").await {
            // It may never have been there.
            let _ = folder.remove(COLOURS).await;
        }
        use_colours(self).await;
        let count = self.editor.peek().palette().iter().count();
        self.say(format!("The {count} colours of the library are in use"));
    }

    /// Fetches everything of the library that isn't on the device yet. It can be stopped by closing the page, and goes
    /// on from there the next time.
    pub async fn keep_library(self) {
        // Without it the browser may throw things away when space runs out, and they are fetched again.
        let _ = device::persist().await;
        let shelves: Vec<Shelf> =
            read_text(KNOWN).and_then(|list| serde_json::from_str(&list).ok()).unwrap_or_default();
        let blocks =
            shelves.iter().flat_map(|shelf| (0..shelf.blocks).map(|at| format!("{PACKS}/{}/{at}", shelf.folder)));
        let blocks: Vec<String> = blocks.collect();
        for (at, some) in blocks.chunks(MANY).enumerate() {
            let fetched = all(some.iter().map(async |path| {
                if device::is_kept(path).await.is_ok_and(|kept| kept.is_truthy()) {
                    Ok(false)
                } else {
                    device::fetched(path, true).await.map(|_| true)
                }
            }));
            for result in fetched.await {
                if let Err(error) = result {
                    return self.fail(format!("The library isn't complete yet: {}", failure(&error)));
                }
            }
            if at % 8 == 0 {
                self.say(format!("Keeping the library: {} %", 100 * at * MANY / blocks.len()));
            }
        }
        self.say("The whole library is on this device");
    }
}
