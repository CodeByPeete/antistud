//! Opening, saving and closing parts, wherever their files are.

use dioxus::prelude::{ReadableExt, WritableExt};
use editor::{
    Copying, Errand, Home, Part, PartId, Problem, Recent, Saved, Saving, StoreError, entries, file_content, read_stl,
    shortcut_target,
};
use js_sys::Uint8Array;
use ldraw::{Document, FileKey, Found, Kind, Layer};
use wasm_bindgen::{JsCast, JsValue};

use crate::app::App;
use crate::device::{self, Chosen, failure};
use crate::folder::Place;
use crate::window;

/// The files that can be opened.
pub const ENDINGS: &str = ".dat,.zip,.stl,.lnk";

impl App {
    /// The name of a part that is open.
    fn name(self, part: PartId) -> String {
        self.editor.peek().parts().iter().find(|open| open.id() == part).map_or("", Part::name).to_owned()
    }

    /// Lets the user choose files and opens them.
    pub async fn open(self) {
        match device::pick(ENDINGS, true).await {
            Ok(files) => self.open_given(&files).await,
            Err(error) => self.fail(failure(&error)),
        }
    }

    /// Opens files that the user chose, dropped or opened with this program, as the browser gives them.
    pub async fn open_given(self, files: &JsValue) {
        if !window::gives(self, files) {
            self.open_chosen(Chosen::read(files).unwrap_or_default()).await;
        }
    }

    async fn open_chosen(self, files: Vec<Chosen>) {
        for file in files {
            let name = file.name.clone();
            if let Err(error) = self.open_one(file).await {
                self.fail(format!("{name}: {error}"));
            }
        }
    }

    async fn open_one(self, file: Chosen) -> Result<(), StoreError> {
        let problem = |problem: Problem| StoreError::Failed(problem.to_string());
        let (stem, ending) = file.name.rsplit_once('.').unwrap_or((&file.name, ""));
        match ending.to_ascii_lowercase().as_str() {
            "stl" => {
                let name = format!("{stem}.dat");
                let imported = read_stl(&file.content, &name, &self.settings.peek().author);
                if imported.facets == 0 {
                    return Err(StoreError::Failed("There is no surface in this file".into()));
                }
                let mut app = self;
                let home = Home::new(Layer::Project, Kind::Part, &name);
                app.editor.write().create(home, imported.document).map_err(problem)?;
                let faulty =
                    if imported.faulty > 0 { format!(", {} were unreadable", imported.faulty) } else { String::new() };
                self.say(format!("{} triangles{faulty}", imported.facets));
                Ok(())
            }
            "zip" => self.open_archive(&file.content).await,
            // A page can't follow it.
            "lnk" => {
                let target = shortcut_target(&file.content).unwrap_or_default();
                Err(StoreError::Failed(format!("This is a shortcut. Open the file itself: {target}")))
            }
            "dat" | "ldr" | "txt" => self.open_part(file).await,
            _ => Err(StoreError::Failed("This program opens .dat, .zip and .stl files".into())),
        }
    }

    async fn open_part(mut self, file: Chosen) -> Result<(), StoreError> {
        let document = Document::read(&file.content);
        let home = match file.handle {
            Some(handle) => match self.place_of(&handle).await {
                Some(home) => home,
                None => {
                    let picked = self.picked.peek().clone();
                    let path = picked.add(&file.name, handle.clone()).await;
                    // It is only missing among the files to open again.
                    let _ = device::remember(&format!("file:{path}"), &handle).await;
                    let home = Home { layer: Layer::Beside, path };
                    self.shelves.write().note_written(&home);
                    home
                }
            },
            // This browser can't write into it, so the project gets a copy.
            None => match self
                .take_in(vec![(Home::new(Layer::Project, kind_of(&document), &file.name), file.content)])
                .await?
            {
                Some(homes) => homes.into_iter().next().ok_or(StoreError::Missing(file.name))?,
                None => return Ok(()),
            },
        };
        self.show_file(home, document);
        Ok(())
    }

    /// The place of a chosen file, if it is in one of the folders.
    async fn place_of(self, handle: &web_sys::FileSystemFileHandle) -> Option<Home> {
        let shelves = self.shelves.peek().clone();
        for (layer, store) in shelves.all() {
            if let Place::Folder(folder) = &*store
                && let Ok(path) = device::path_in(folder.handle(), handle).await
                && let Some(path) = path.as_string()
            {
                return Some(Home { layer, path });
            }
        }
        None
    }

    /// Shows a part that is in a file and notes that it was open.
    fn show_file(mut self, home: Home, document: Document) {
        let project = self.settings.peek().project.clone();
        self.settings.write().note_recent(Recent::File(project, home.clone()));
        self.editor.write().open_at(home, document);
    }

    /// Copies files into the project, after asking about those that are there with other content. Nothing if the user
    /// doesn't want to.
    async fn take_in(mut self, files: Vec<(Home, Vec<u8>)>) -> Result<Option<Vec<Home>>, StoreError> {
        let shelves = self.shelves.peek().clone();
        let mut replaced = Vec::new();
        for (home, content) in &files {
            if shelves.read(&home.key()).await.is_ok_and(|there| there != *content) {
                replaced.push(home.name().to_owned());
            }
        }
        if !replaced.is_empty() {
            let text = format!("The project has these with other content: {}", replaced.join(", "));
            if self.ask("Replace files?", text, &["Replace", "Cancel"]).await != Some(0) {
                return Ok(None);
            }
        }
        for (home, content) in &files {
            shelves.write(home, content).await?;
            self.shelves.write().note_written(home);
            if home.path.to_lowercase().ends_with(".dat") {
                self.editor.write().update_library(|library| library.insert(home.key(), Document::read(content)));
            }
        }
        Ok(Some(files.into_iter().map(|(home, _)| home).collect()))
    }

    /// Takes an archive into the project and opens what no other file in it needs.
    async fn open_archive(self, archive: &[u8]) -> Result<(), StoreError> {
        let mut files = Vec::new();
        for entry in entries(archive)?.iter().filter(|entry| !entry.path.ends_with('/')) {
            let path = entry.path.to_lowercase();
            if path.ends_with(".dat") {
                let content = entry.content()?;
                let name = entry.path.rsplit('/').next().unwrap_or(&entry.path);
                let kind = Kind::of_path(&path).unwrap_or_else(|| kind_of(&Document::read(&content)));
                files.push((Home::new(Layer::Project, kind, name), content));
            } else if path.ends_with(".png") {
                let name = entry.path.rsplit('/').next().unwrap_or(&entry.path);
                files.push((Home { layer: Layer::Project, path: format!("parts/textures/{name}") }, entry.content()?));
            }
        }
        if files.is_empty() {
            return Err(StoreError::Failed("There are no parts in this archive".into()));
        }
        let Some(homes) = self.take_in(files).await? else { return Ok(()) };
        let parts: Vec<(Home, Document)> = {
            let editor = self.editor.peek();
            let library = editor.library();
            let known = homes.iter().filter_map(|home| Some((home.clone(), library.document(&home.key())?.clone())));
            let known: Vec<_> = known.collect();
            let is_used = |home: &Home| {
                let users = editor::users(library, Layer::Project, &home.key());
                users.iter().any(|(file, _)| known.iter().any(|(other, _)| other.key() == *file))
            };
            known.iter().filter(|(home, _)| !is_used(home)).cloned().collect()
        };
        parts.into_iter().for_each(|(home, document)| self.show_file(home, document));
        Ok(())
    }

    /// Opens a file of a project or a library.
    pub async fn open_file(self, file: FileKey) {
        let open = self.editor.peek().parts().iter().find(|part| part.file() == Some(&file)).map(Part::id);
        if let Some(open) = open {
            let mut app = self;
            return app.editor.write().show(open);
        }
        if window::asks(self, || Errand::Open(file.clone())) {
            return;
        }
        let shelves = self.shelves.peek().clone();
        let path = shelves.find(&file).map(|(_, path)| path.to_owned());
        match (path, shelves.read(&file).await) {
            (Some(path), Ok(content)) => {
                self.show_file(Home { layer: file.layer, path }, Document::read(&content));
            }
            (_, Err(error)) => self.fail(error),
            (None, _) => self.fail(StoreError::Missing(file.path.to_string())),
        }
    }

    /// Opens a file again, in its project.
    pub async fn open_recent(self, project: String, home: Home) {
        if window::asks(self, || Errand::OpenAgain(project.clone(), home.clone())) {
            return;
        }
        if home.layer == Layer::Project && project != self.settings.peek().project {
            self.switch_project(project.clone()).await;
            if self.settings.peek().project != project {
                return;
            }
        }
        self.open_again(home).await;
    }

    /// Opens a file that was open before, wherever it was.
    pub async fn open_again(self, home: Home) {
        if home.layer != Layer::Beside {
            return self.open_file(home.key()).await;
        }
        let Some(handle) = remembered_file(&home.path).await else {
            return self.fail(format!("The browser has forgotten where {} is. Open it again", home.name()));
        };
        // The press that led here lets the browser ask.
        let is_allowed = device::is_allowed(&handle, true).await.is_ok_and(|is_allowed| is_allowed.is_truthy());
        match device::read(&handle).await {
            Ok(content) if is_allowed => {
                let content = Uint8Array::new(&content).to_vec();
                self.open_chosen(vec![Chosen { name: home.name().to_owned(), content, handle: Some(handle) }]).await;
            }
            Ok(_) => {}
            Err(error) => self.fail(failure(&error)),
        }
    }

    /// Opens the file that a line of a part names.
    pub async fn open_reference(self, name: &str) {
        let found = self.editor.peek().library().find(name);
        match found {
            Found::Here(file, _) | Found::NotLoaded(file) => self.open_file(file).await,
            Found::Missing => self.say(format!("{name} doesn't exist")),
        }
    }

    /// Writes parts to their files, with a question wherever something could get lost. Says whether all of them are
    /// saved.
    pub async fn save(mut self, parts: Vec<PartId>) -> bool {
        let count = parts.len();
        let mut saved = 0;
        for part in parts {
            let is_draft = self.editor.peek().parts().iter().any(|open| open.id() == part && open.is_draft());
            if is_draft {
                // Nobody has chosen its name yet.
                self.editor.write().show(part);
                let done = self.fill("save-as").await;
                let Some(done) = done else { return false };
                if !Box::pin(self.finish(done)).await {
                    return false;
                }
                continue;
            }
            match self.save_one(part).await {
                Ok(true) => saved += 1,
                Ok(false) => return false,
                Err(error) => {
                    self.fail(format!("{} isn't saved: {error}", self.name(part)));
                    return false;
                }
            }
        }
        match (count, saved) {
            (1, 1) => self.say("Saved"),
            (_, 0) => {}
            (_, saved) => self.say(format!("Saved {saved} parts")),
        }
        true
    }

    async fn save_one(mut self, part: PartId) -> Result<bool, StoreError> {
        let mut answered: Option<Document> = None;
        loop {
            let Some(mut saving) = self.editor.peek().saving(part) else { return Ok(true) };
            let Some(to) = self.shelves.peek().writable(saving.home.layer) else {
                let text = "Files of the library stay as they are. The project gets a version of its own.";
                if self.ask("Take it into the project?", text, &["Take it", "Cancel"]).await != Some(0) {
                    return Ok(false);
                }
                let home = Home { layer: Layer::Project, path: saving.home.path };
                self.editor.write().rename(part, home).map_err(|problem| StoreError::Failed(problem.to_string()))?;
                continue;
            };
            if let Some(there) = answered.take() {
                saving = saving.anyway(there);
            }
            let there = match saving.run(&*to, Some(&*to)).await {
                Ok(Saved::Written) => {
                    self.note_written(&saving);
                    return Ok(true);
                }
                Ok(Saved::Changed(there)) => there,
                // The allowance for a folder ends with the page. Another press can renew it.
                Err(StoreError::Forbidden(_)) if self.allow(saving.home.layer).await => continue,
                Err(error) => return Err(error),
            };
            let name = saving.home.name();
            let is_new = saving.is_first();
            let (title, text) = if is_new {
                (format!("Replace {name}?"), "There is a file with this name and other content.")
            } else {
                (format!("{name} was changed elsewhere"), "Another program has written the file since you opened it.")
            };
            let answers: &[&str] =
                if is_new { &["Replace", "Cancel"] } else { &["Keep mine", "Take the other version", "Cancel"] };
            match self.ask(&title, text, answers).await {
                Some(0) => answered = Some(there),
                Some(1) if !is_new => {
                    let taken = self.change(|editor| {
                        editor.replace(part, &there)?;
                        editor.note_saved(part, there);
                        Ok(())
                    });
                    self.say_done("This is the other version");
                    return Ok(taken.is_some());
                }
                _ => return Ok(false),
            }
        }
    }

    fn note_written(mut self, saving: &Saving) {
        self.shelves.with_mut(|shelves| {
            if let Some(old) = &saving.old {
                shelves.note_removed(old);
            }
            shelves.note_written(&saving.home);
        });
        self.editor.write().note_written(saving);
        let project = self.settings.peek().project.clone();
        self.settings.write().note_recent(Recent::File(project, saving.home.clone()));
        if saving.home.layer == Layer::Beside
            && let Some(handle) = self.picked.peek().handle(&saving.home.path)
        {
            let name = format!("file:{}", saving.home.path);
            wasm_bindgen_futures::spawn_local(async move { drop(device::remember(&name, &handle).await) });
        }
    }

    /// Asks the browser to let this program use a folder again. The press on the answer is what it wants to see.
    async fn allow(self, layer: Layer) -> bool {
        let Some(store) = self.shelves.peek().writable(layer) else { return false };
        let Place::Folder(folder) = &*store else { return false };
        let handle = folder.handle().clone();
        self.allow_folder(&handle).await
    }

    /// The same for a folder that isn't in use yet.
    pub async fn allow_folder(self, folder: &web_sys::FileSystemDirectoryHandle) -> bool {
        if device::is_allowed(folder, false).await.is_ok_and(|is_allowed| is_allowed.is_truthy()) {
            // It isn't about the allowance.
            return false;
        }
        let text = "The browser forgets it when the page is closed.";
        let title = format!("Use the folder “{}” again?", folder.name());
        self.ask(&title, text, &["Allow", "Cancel"]).await == Some(0)
            && device::is_allowed(folder, true).await.is_ok_and(|is_allowed| is_allowed.is_truthy())
    }

    /// Asks what to do with parts that aren't saved, one after the other. Says whether to go on.
    pub async fn settle(self, parts: Vec<PartId>) -> bool {
        for part in parts {
            let is_changed = {
                let editor = self.editor.peek();
                let part = editor.parts().iter().find(|open| open.id() == part);
                part.is_some_and(|part| part.is_changed() && !part.is_untouched())
            };
            if !is_changed {
                continue;
            }
            let title = format!("Save changes to {}?", self.name(part));
            match self.ask(&title, "Without saving they are gone.", &["Save", "Don't save", "Cancel"]).await {
                Some(0) => {
                    if !Box::pin(self.save(vec![part])).await {
                        return false;
                    }
                }
                Some(1) => {}
                _ => return false,
            }
        }
        true
    }

    /// Closes a part, after asking about what isn't saved. The files of a review go without a question.
    pub async fn close(mut self, part: PartId) -> bool {
        if window::asks(self, || Errand::Close(part)) {
            return true;
        }
        let is_reviewed = self.review.peek().is_some();
        let may_close = is_reviewed || self.settle(vec![part]).await;
        if may_close {
            self.editor.write().close(part);
        }
        may_close
    }

    /// Gives the user a part with everything it needs, in an archive with this name. Without one, a part that needs
    /// nothing else stays a single file.
    pub async fn export(self, part: PartId, name: Option<String>) {
        let shelves = self.shelves.peek().clone();
        let (home, document, library) = {
            let editor = self.editor.peek();
            let Some(part) = editor.parts().iter().find(|open| open.id() == part) else { return };
            (part.home().clone(), part.document().clone(), editor.library().clone())
        };
        let archive = shelves.archive(&library, &home, &document).await;
        let (name, content) = match name {
            Some(name) => (name, archive.content),
            None if archive.files == 1 => (home.name().to_owned(), file_content(&document)),
            None => (format!("{}.zip", home.name().trim_end_matches(".dat")), archive.content),
        };
        device::download(&name, Uint8Array::from(&content[..]));
        let missing: Vec<&str> = archive.missing.keys().map(String::as_str).collect();
        if missing.is_empty() {
            self.say(format!("{name} is with your downloads"));
        } else {
            self.fail(format!("{name} is with your downloads, but these files don't exist: {}", missing.join(", ")));
        }
    }

    /// Copies a part to the unofficial library.
    pub async fn copy_to_unofficial(mut self, part: PartId, with: Copying) {
        let shelves = self.shelves.peek().clone();
        let (home, document, library) = {
            let editor = self.editor.peek();
            let Some(part) = editor.parts().iter().find(|open| open.id() == part) else { return };
            (part.home().clone(), part.document().clone(), editor.library().clone())
        };
        let copies = shelves.copies(&library, &home, &document, with).await;
        let replaced: Vec<&str> = copies.iter().filter(|copy| copy.replaces).map(|copy| copy.home.name()).collect();
        if !replaced.is_empty() {
            let text = format!("The unofficial library has these with other content: {}", replaced.join(", "));
            if self.ask("Replace files?", text, &["Replace", "Cancel"]).await != Some(0) {
                return;
            }
        }
        let count = copies.len();
        for copy in copies {
            if let Err(error) = shelves.write(&copy.home, &file_content(&copy.document)).await {
                return self.fail(error);
            }
            self.shelves.write().note_written(&copy.home);
            self.editor.write().update_library(|library| library.insert(copy.home.key(), copy.document));
        }
        self.say(format!("{count} file{} copied to the unofficial library", if count == 1 { "" } else { "s" }));
    }
}

/// What the header of a part says it is.
fn kind_of(document: &Document) -> Kind {
    document.lines().take(10).find_map(|line| Kind::of_header(line.text())).unwrap_or(Kind::Part)
}

/// The handle of a file that was opened alone before.
pub async fn remembered_file(path: &str) -> Option<web_sys::FileSystemFileHandle> {
    let handle = device::remembered(&format!("file:{path}")).await.ok()?;
    (!handle.is_undefined()).then(|| handle.unchecked_into())
}
