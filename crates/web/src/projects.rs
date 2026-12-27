//! Which folder is worked in, what is in it, and what changed there meanwhile.

use dioxus::prelude::{ReadableExt, WritableExt};
use editor::{Errand, Home, Memory, News, Part, PartId, Recent, Store, StoreError};
use ldraw::{Document, FileKey, Layer};
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::FileSystemDirectoryHandle;

use crate::app::App;
use crate::device::{self, failure};
use crate::folder::{Folder, Place};
use crate::{library, safety, window};

/// Where the browser's own storage has the projects.
const PROJECTS: &str = "projects";
/// Where it has own files of the unofficial library, which hide those of the pack.
const UNOFFICIAL: &str = "unofficial";
/// So many titles are read at once.
const MANY: usize = 1000;

impl App {
    /// Gets everything ready that needs time. The page can be used meanwhile.
    pub async fn start(self) {
        let mut app = self;
        let picked = Place::Picked(self.picked.peek().clone());
        app.shelves.write().put(Layer::Beside, &Rc::new(picked), true, Vec::new());
        let libraries = async {
            for layer in [Layer::Unofficial, Layer::Official] {
                if let Some(folder) = remembered_folder(library_name(layer)).await
                    && (is_allowed(&folder).await || self.allow_folder(&folder).await)
                {
                    self.use_library(layer, folder).await;
                } else if layer == Layer::Unofficial {
                    self.use_own_unofficial().await;
                }
            }
            library::open(self).await;
        };
        libraries.await;
        let project = self.settings.peek().project.clone();
        if !self.use_project(&project).await {
            let first = editor::Settings::default().project;
            self.use_project(&first).await;
        }
        if self.is_second {
            return;
        }
        safety::offer(self).await;
        self.open_address().await;
        let opened = wasm_bindgen::prelude::Closure::<dyn Fn(JsValue)>::new(move |files: JsValue| {
            wasm_bindgen_futures::spawn_local(async move { self.open_given(&files).await });
        });
        device::on_opened(&opened.into_js_value());
    }

    /// Opens the file that the address names, for example `?open=parts/3001.dat`.
    async fn open_address(self) {
        let address = web_sys::window().and_then(|window| window.location().search().ok()).unwrap_or_default();
        let Ok(words) = web_sys::UrlSearchParams::new_with_str(&address) else { return };
        if let Some(name) = words.get("open") {
            self.open_reference(&name).await;
        }
    }

    fn report<T>(self, result: Result<T, StoreError>) -> Option<T> {
        result.map_err(|error| self.fail(error)).ok()
    }

    /// Adds a place and lists its files.
    async fn put(mut self, layer: Layer, place: Place, is_writable: bool) -> Result<(), StoreError> {
        let paths = place.list().await?;
        let news = self.shelves.write().put(layer, &Rc::new(place), is_writable, paths);
        self.editor.write().note_news(&news, &[layer]);
        Ok(())
    }

    /// Takes everything away from a layer.
    fn empty(mut self, layer: Layer) {
        self.shelves.write().clear(layer);
        self.editor.write().update_library(|library| library.clear(layer));
    }

    /// The names of all projects.
    pub async fn projects(self) -> Vec<String> {
        let own = match Folder::own(PROJECTS).await {
            Ok(folder) => folder.folders().await.unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        let remembered = device::all_remembered().await.map(|names| device::texts(&names)).unwrap_or_default();
        let folders = remembered.iter().filter_map(|name| Some(name.strip_prefix("project:")?.to_owned()));
        let mut names: Vec<String> = own.into_iter().chain(folders).collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Works in a project from now on. Its files are read, as somebody will want them.
    pub async fn use_project(mut self, name: &str) -> bool {
        let place = match remembered_folder(&format!("project:{name}")).await {
            Some(folder) if is_allowed(&folder).await || self.allow_folder(&folder).await => {
                watch(self, &folder).await;
                Place::Folder(Folder::new(folder))
            }
            Some(_) => return false,
            None => Folder::own(&format!("{PROJECTS}/{name}")).await.map_or_else(
                |error| {
                    self.fail(format!("This browser keeps no files here, so save copies of your parts: {error}"));
                    memory()
                },
                Place::Folder,
            ),
        };
        self.show_project(name, place).await;
        self.settings.with_mut(|settings| {
            name.clone_into(&mut settings.project);
            settings.note_recent(Recent::Project(name.to_owned()));
        });
        true
    }

    /// Shows the files of a place as the project.
    pub async fn show_project(self, name: &str, place: Place) {
        self.empty(Layer::Project);
        let put = self.put(Layer::Project, place, true).await;
        self.report(put.map_err(|error| StoreError::Failed(format!("The project {name} can't be read: {error}"))));
        self.read_all(Layer::Project).await;
    }

    /// Reads all parts of a layer that aren't read yet.
    async fn read_all(mut self, layer: Layer) {
        let shelves = self.shelves.peek().clone();
        let files = self.parts_of(layer, |library, file| library.document(file).is_none());
        let documents = shelves.documents(files).await;
        self.editor.write().update_library(|library| library.complete(documents));
    }

    fn parts_of(self, layer: Layer, wanted: impl Fn(&ldraw::Library, &FileKey) -> bool) -> Vec<FileKey> {
        let editor = self.editor.peek();
        let library = editor.library();
        let files = library.files().filter(|file| file.layer == layer && file.path.ends_with(".dat"));
        files.filter(|file| wanted(library, file)).cloned().collect()
    }

    /// Lets go of the project after asking about everything in it. Says whether to go on.
    async fn leave_project(mut self) -> bool {
        let in_project: Vec<PartId> = {
            let editor = self.editor.peek();
            editor.parts().iter().filter(|part| part.home().layer == Layer::Project).map(Part::id).collect()
        };
        if in_project.is_empty() {
            return true;
        }
        if !self.settle(in_project.clone()).await {
            return false;
        }
        let text = "Parts that stay open go into the other project when you save them.";
        match self.ask("Close your parts?", text, &["Close them", "Keep them open", "Cancel"]).await {
            Some(0) => self.editor.with_mut(|editor| in_project.into_iter().for_each(|part| editor.close(part))),
            Some(1) => {
                for part in in_project {
                    self.change(|editor| editor.note_file(part, None));
                }
            }
            _ => return false,
        }
        true
    }

    /// Works in another project, after asking about this one.
    pub async fn switch_project(self, name: String) {
        if window::asks(self, || Errand::Project(name.clone())) {
            return;
        }
        // Files of somebody else are nothing to ask about.
        let is_free = self.leave_review().is_some() || self.leave_project().await;
        if is_free && self.use_project(&name).await {
            self.say(format!("This is the project {name}"));
        }
    }

    /// Begins a project. One that is there already can be used as well.
    pub async fn new_project(self, name: String) {
        if self.projects().await.contains(&name) {
            let text = "Its files stay. You can go on in it or choose another name.";
            match self
                .ask(&format!("There is a project {name} already"), text, &["Use it", "Another name", "Cancel"])
                .await
            {
                Some(0) => {}
                Some(1) => return self.run("new-project"),
                _ => return,
            }
        }
        self.switch_project(name).await;
    }

    /// Gives the project another name. All files are copied before the old ones go.
    pub async fn rename_project(mut self, name: String) {
        let old = self.settings.peek().project.clone();
        if self.projects().await.contains(&name) {
            return self.fail(format!("There is a project {name} already"));
        }
        if remembered_folder(&format!("project:{old}")).await.is_some() {
            return self.fail("Rename the folder on your device and choose it again");
        }
        let copied = async {
            let (from, to) =
                (Folder::own(&format!("{PROJECTS}/{old}")).await?, Folder::own(&format!("{PROJECTS}/{name}")).await?);
            for path in from.list().await? {
                to.write(&path, &from.read(&path).await?).await?;
            }
            Ok::<_, StoreError>(to)
        };
        let to = match copied.await {
            Ok(to) => to,
            Err(error) => return self.fail(format!("The project can't be renamed: {error}")),
        };
        self.shelves.write().clear(Layer::Project);
        if self.report(self.put(Layer::Project, Place::Folder(to), true).await).is_none() {
            return;
        }
        self.settings.with_mut(|settings| {
            settings.recent.retain(|recent| *recent != Recent::Project(old.clone()));
            settings.note_recent(Recent::Project(name.clone()));
            settings.project.clone_from(&name);
        });
        if let Ok(projects) = Folder::own(PROJECTS).await {
            self.report(projects.remove_folder(&old).await);
        }
        self.say(format!("The project is {name} now"));
    }

    /// Lets the user choose a folder of the device for a layer.
    pub async fn choose_folder(self, layer: Layer) {
        if !device::can_pick_folders() {
            return self.fail("This browser can't use folders of your device. Your files are in its own storage");
        }
        let folder: FileSystemDirectoryHandle = match device::pick_folder().await {
            Ok(folder) if folder.is_null() => return,
            Ok(folder) => folder.unchecked_into(),
            Err(error) => return self.fail(failure(&error)),
        };
        if layer == Layer::Project {
            let mut name = folder.name();
            let known = self.projects().await;
            if known.contains(&name) && remembered_folder(&format!("project:{name}")).await.is_none() {
                name = format!("{name} (folder)");
            }
            // Without it the folder only has to be chosen again.
            let _ = device::remember(&format!("project:{name}"), &folder).await;
            return self.switch_project(name).await;
        }
        if device::folder_in(&folder, "parts", false).await.is_err() {
            return self.fail(format!("There is no folder “parts” in “{}”", folder.name()));
        }
        let _ = device::remember(library_name(layer), &folder).await;
        self.empty(layer);
        self.use_library(layer, folder.clone()).await;
        // The unofficial library is usually a folder in the official one.
        if layer == Layer::Official
            && remembered_folder(library_name(Layer::Unofficial)).await.is_none()
            && let Ok(inner) = device::folder_in(&folder, "Unofficial", true).await
        {
            let _ = device::remember(library_name(Layer::Unofficial), &inner).await;
            self.empty(Layer::Unofficial);
            self.use_library(Layer::Unofficial, inner.unchecked_into()).await;
        }
    }

    /// Uses the libraries that come with the page again.
    pub async fn usual_folder(self, _: Layer) {
        for layer in [Layer::Official, Layer::Unofficial] {
            let _ = device::forget(library_name(layer)).await;
            self.empty(layer);
        }
        self.use_own_unofficial().await;
        library::open(self).await;
    }

    /// Own files of the unofficial library, in front of those that come with the page.
    async fn use_own_unofficial(self) {
        let own = Folder::own(UNOFFICIAL).await.map_or_else(|_| memory(), Place::Folder);
        self.report(self.put(Layer::Unofficial, own, true).await);
        self.read_all(Layer::Unofficial).await;
    }

    /// Uses a folder as a library, and reads the titles while somebody works already.
    async fn use_library(mut self, layer: Layer, folder: FileSystemDirectoryHandle) {
        if self.report(self.put(layer, Place::Folder(Folder::new(folder)), layer == Layer::Unofficial).await).is_none()
        {
            return;
        }
        if layer == Layer::Official {
            library::use_colours(self).await;
        }
        let shelves = self.shelves.peek().clone();
        for files in self.parts_of(layer, |library, file| library.title(file) == Some("")).chunks(MANY) {
            let titles = shelves.titles(files.to_vec()).await;
            self.editor.write().update_library(|library| {
                let known: Vec<_> = titles.into_iter().filter(|(file, _)| library.title(file) == Some("")).collect();
                known.into_iter().for_each(|(file, title)| library.list_titled(file, title));
            });
        }
    }

    /// Looks what other programs did with the files.
    pub async fn synchronise(mut self, says: bool) {
        let mut all = News::default();
        let mut layers = Vec::new();
        let shelves = self.shelves.peek().clone();
        for (layer, store) in shelves.changing().into_iter().filter(|(layer, _)| *layer != Layer::Beside) {
            match store.list().await {
                Ok(paths) => {
                    let news = self.shelves.write().put(layer, &store, true, paths);
                    all.new.extend(news.new);
                    all.gone.extend(news.gone);
                    layers.push(layer);
                }
                Err(error) => tracing::debug!(%error, "can't look into a folder"),
            }
        }
        if says || !all.new.is_empty() || !all.gone.is_empty() {
            self.editor.write().note_news(&all, &layers);
            self.read_all(Layer::Project).await;
        }
        // The first window has the files of the open parts.
        if self.is_second {
            return;
        }
        let open: Vec<(PartId, Home)> = {
            let editor = self.editor.peek();
            let saved = editor.parts().iter().filter(|part| !part.is_new() && part.home().layer != Layer::Official);
            saved.map(|part| (part.id(), part.home().clone())).collect()
        };
        let mut unsaved = 0;
        for (part, home) in open {
            let there = match shelves.read(&home.key()).await {
                Ok(content) => Some(Document::read(&content)),
                Err(StoreError::Missing(_)) => None,
                Err(_) => continue,
            };
            // Saving looks again, so nothing gets lost if this is old by now.
            let known = self.editor.peek().parts().iter().find(|open| open.id() == part).map(|part| {
                part.saved_document().is_some_and(|known| there.as_ref().is_some_and(|there| *there == *known))
            });
            if known == Some(false) {
                let is_unsaved = self.change(|editor| editor.note_file(part, there.as_ref()));
                unsaved += usize::from(is_unsaved == Some(true));
            }
        }
        if says {
            let text = format!(
                "{} new, {} gone, {unsaved} open with changes that aren't saved",
                all.new.len(),
                all.gone.len()
            );
            self.say(text);
        }
    }
}

/// Under which name the folder of a library is remembered.
pub const fn library_name(layer: Layer) -> &'static str {
    match layer {
        Layer::Official => "official",
        _ => "unofficial",
    }
}

fn memory() -> Place {
    Place::Memory(Memory::default())
}

/// A folder that the user allowed before.
pub async fn remembered_folder(name: &str) -> Option<FileSystemDirectoryHandle> {
    let handle = device::remembered(name).await.ok()?;
    (!handle.is_undefined()).then(|| handle.unchecked_into())
}

async fn is_allowed(folder: &FileSystemDirectoryHandle) -> bool {
    device::is_allowed(folder, false).await.is_ok_and(|is_allowed| is_allowed.is_truthy())
}

/// Hears about changes by other programs, where the browser tells. Elsewhere it is looked when the window is used again.
async fn watch(app: App, folder: &FileSystemDirectoryHandle) {
    let changed = wasm_bindgen::prelude::Closure::<dyn Fn()>::new(move || {
        wasm_bindgen_futures::spawn_local(app.synchronise(false));
    });
    // It only means looking later.
    let _ = device::watch(folder, &changed.into_js_value()).await;
}
