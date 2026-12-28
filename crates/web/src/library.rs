//! The parts library that comes with the page.

use std::collections::BTreeSet;

use dioxus::prelude::{ReadableExt, WritableExt};
use editor::{Packs, Shelf, Shelves, Store, StoreError, all};
use ldraw::{FileKey, Layer, Palette};
use wasm_bindgen_futures::spawn_local;

use crate::app::App;
use crate::device;
use crate::folder::{Folder, PACKS, Place, Site};
use crate::settings::{read_text, write_text};

/// The colours of the library.
const COLOURS: &str = "LDConfig.ldr";
/// The list of packs that were whole the last time.
const KNOWN: &str = "packs";
/// So many blocks are fetched at once.
const MANY: usize = 16;

/// Opens the packs for some layers.
pub async fn open(app: App, layers: &[Layer]) {
    let newest = Site.read("packs.json").await.map(|list| String::from_utf8_lossy(&list).into_owned());
    let mut result = newest.as_ref().map(drop).map_err(Clone::clone);
    // A newer library counts only once it is there. Until then, and without a net, it is the one from the last time.
    for list in newest.into_iter().chain(read_text(KNOWN)) {
        result = open_all(app, &list, layers).await;
        if result.is_ok() {
            write_text(KNOWN, &list);
            break;
        }
    }
    if app.report(result.map_err(|error| format!("The parts library is missing: {error}"))).is_some() {
        use_colours(app).await;
    }
}

async fn open_all(app: App, list: &str, layers: &[Layer]) -> Result<(), StoreError> {
    let shelves = read_shelves(list).ok_or_else(|| StoreError::Damaged("packs.json".into()))?;
    let kept = shelves.iter().map(|shelf| format!("{PACKS}/{}/", shelf.folder)).collect();
    for (layer, packs) in Packs::all(Site, shelves.into_iter().filter(|shelf| layers.contains(&shelf.layer))).await? {
        app.add(&Shelves::with(layer, Place::Packs(packs), false).await?);
    }
    // Old files only take space.
    let _ = device::keep_only(kept).await;
    Ok(())
}

fn read_shelves(list: &str) -> Option<Vec<Shelf>> {
    serde_json::from_str(list).ok()
}

/// The packs that are in use.
pub fn known_shelves() -> Vec<Shelf> {
    read_text(KNOWN).as_deref().and_then(read_shelves).unwrap_or_default()
}

/// Reads the colours: those the user chose, or else those of the library.
pub async fn use_colours(mut app: App) {
    let own = async { Folder::own("").await?.read(COLOURS).await };
    let colours = match own.await {
        Ok(colours) => Ok(colours),
        Err(_) => {
            let shelves = app.shelves.peek().clone();
            shelves.read(&FileKey::new(Layer::Official, COLOURS)).await
        }
    };
    if let Some(colours) = app.report(colours.map_err(|error| format!("The colours are missing: {error}"))) {
        app.editor.write().set_palette(Palette::read(&String::from_utf8_lossy(&colours)));
    }
}

/// Brings files into the editor with everything they need, all at once.
pub fn load(mut app: App, mut files: BTreeSet<FileKey>) {
    files.retain(|file| !app.asked.peek().contains(file));
    if files.is_empty() {
        return;
    }
    app.asked.write().extend(files.iter().cloned());
    spawn_local(async move {
        app.read(async |shelves, library| shelves.load(library, files.clone()).await).await;
        app.asked.write().retain(|file| !files.contains(file));
    });
}

impl App {
    /// Lets the user choose a file with the definitions of all colours.
    pub async fn choose_colours(self) {
        let Some(file) = self.choose(".ldr").await else { return };
        let count = Palette::read(&String::from_utf8_lossy(&file.content)).iter().count();
        if count == 0 {
            return self.fail(format!("There are no colours in {}", file.name));
        }
        let stored = async { Folder::own("").await?.write(COLOURS, &file.content).await };
        if self.report(stored.await).is_some() {
            use_colours(self).await;
            self.say(format!("{count} colours of {} are in use", file.name));
        }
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
        let shelves = known_shelves();
        let blocks =
            shelves.iter().flat_map(|shelf| (0..shelf.blocks).map(|at| format!("{PACKS}/{}/{at}", shelf.folder)));
        let blocks: Vec<String> = blocks.collect();
        for (at, some) in blocks.chunks(MANY).enumerate() {
            let kept: Result<(), _> =
                all(some.iter().map(async |path| device::keep(path).await)).await.into_iter().collect();
            if self.report(kept.map_err(|error| format!("The library isn't complete yet: {error}"))).is_none() {
                return;
            }
            if at % 8 == 0 {
                self.say(format!("Keeping the library: {} %", 100 * at * MANY / blocks.len()));
            }
        }
        self.say("The whole library is on this device");
    }
}
