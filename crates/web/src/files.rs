//! Opening, saving and closing parts, wherever their files are.

use std::collections::BTreeSet;
use std::sync::Arc;

use dioxus::prelude::{ReadableExt, WritableExt};
use editor::{
    Copying, Errand, Home, News, Part, PartId, Recent, Saved, StoreError, entries, file_content, read_stl,
    shortcut_target, uses,
};
use ldraw::{Document, FileKey, Found, Kind, Layer, Library};
use wasm_bindgen::JsValue;
use web_sys::{FileSystemDirectoryHandle, FileSystemFileHandle};

use crate::app::App;
use crate::device::{self, Chosen};
use crate::folder::{Folder, Picked, Place};
use crate::window;

/// The files that can be opened.
pub const ENDINGS: &str = ".dat,.zip,.stl,.lnk";
/// So many bytes may be in an archive.
const LARGEST: usize = 256 << 20;

impl App {
    /// The name of a part that is open.
    fn name(self, part: PartId) -> String {
        self.editor.peek().get(part).map_or("", Part::name).to_owned()
    }

    /// Lets the user choose files and opens them.
    pub async fn open(self) {
        if let Some(files) = self.report(device::pick(ENDINGS, true).await) {
            self.open_given(&files).await;
        }
    }

    /// Lets the user choose one file.
    pub async fn choose(self, endings: &str) -> Option<Chosen> {
        Chosen::read(&self.report(device::pick(endings, false).await)?).pop()
    }

    /// Opens files that the user chose, dropped or opened with this program, as the browser gives them.
    pub async fn open_given(self, files: &JsValue) {
        if window::gives(self, files) {
            return;
        }
        for file in Chosen::read(files) {
            self.open_chosen(file).await;
        }
    }

    async fn open_chosen(self, file: Chosen) {
        let name = file.name.clone();
        self.report(self.open_one(file).await.map_err(|error| format!("{name}: {error}")));
    }

    async fn open_one(mut self, file: Chosen) -> Result<(), StoreError> {
        let (stem, ending) = file.name.rsplit_once('.').unwrap_or((&file.name, ""));
        match ending.to_ascii_lowercase().as_str() {
            "stl" => {
                let name = format!("{stem}.dat");
                let imported = read_stl(&file.content, &name, &self.settings.peek().author);
                if imported.facets == 0 {
                    return Err(StoreError::Failed("There is no surface in this file".into()));
                }
                self.editor.write().create(Home::new(Layer::Project, Kind::Part, &name), imported.document)?;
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

    async fn open_part(self, file: Chosen) -> Result<(), StoreError> {
        let document = Document::read(&file.content);
        let home = match file.handle {
            Some(handle) => match self.place_of(&handle).await {
                Some(home) => home,
                None => Home { layer: Layer::Beside, path: Picked::add(&file.name, &handle).await },
            },
            // This browser can't write into it, so the project gets a copy.
            None => {
                let home = Home::new(Layer::Project, kind_of(&document), &file.name);
                if !self.write_files(&[(home.clone(), file.content)], "The project").await? {
                    return Ok(());
                }
                home
            }
        };
        self.shelves.peek().note(&home);
        self.show_file(home, document);
        Ok(())
    }

    /// The place of a chosen file, if it is in one of the folders.
    async fn place_of(self, file: &FileSystemFileHandle) -> Option<Home> {
        let shelves = self.shelves.peek().clone();
        for (layer, place) in shelves.all() {
            if let Place::Folder(Folder(folder)) = place
                && let Ok(Some(path)) = device::path_in(folder, file).await
            {
                return Some(Home { layer, path });
            }
        }
        None
    }

    /// Shows a part that is in a file and notes that it was open.
    fn show_file(mut self, home: Home, document: Document) {
        self.note_recent(&home);
        self.editor.write().open_at(home, document);
    }

    fn note_recent(mut self, home: &Home) {
        // What goes when the page is closed can't be opened again.
        if !matches!(self.shelves.peek().writable(home.layer), Some(Place::Memory(_))) {
            let project = self.editor.peek().project.clone();
            self.settings.write().note_recent(Recent::File(project, home.clone()));
        }
    }

    /// Writes files after asking about those that are there with other content. Says whether the user wants that.
    pub async fn write_files(mut self, files: &[(Home, Vec<u8>)], place: &str) -> Result<bool, StoreError> {
        let shelves = self.shelves.peek().clone();
        let replaced: Vec<&str> = shelves.replaced(files).await.into_iter().map(Home::name).collect();
        if !replaced.is_empty() {
            let text = format!("{place} has these with other content: {}", replaced.join(", "));
            if self.ask("Replace files?", text, &["Replace", "Cancel"]).await != Some(0) {
                return Ok(false);
            }
        }
        for (home, content) in files {
            shelves.write(home, content).await?;
        }
        let parts = files.iter().map(|(home, content)| (home.key(), content));
        let parts = parts.filter(|(file, _)| file.path.ends_with(".dat"));
        let rewritten = parts.map(|(file, content)| (file, Document::read(content))).collect();
        self.editor.write().note_news(&News { rewritten, ..News::default() });
        self.follow(&shelves).await;
        Ok(true)
    }

    /// Takes an archive into the project and opens what no other file in it needs.
    async fn open_archive(self, archive: &[u8]) -> Result<(), StoreError> {
        let mut files = Vec::new();
        for entry in entries(archive, LARGEST)? {
            let (path, name) = (entry.path.to_lowercase(), entry.path.rsplit('/').next().unwrap_or(&entry.path));
            if path.ends_with(".dat") {
                let content = entry.content()?;
                let kind = Kind::of_path(&path).unwrap_or_else(|| kind_of(&Document::read(&content)));
                files.push((Home::new(Layer::Project, kind, name), content));
            } else if path.ends_with(".png") {
                files.push((Home { layer: Layer::Project, path: format!("parts/textures/{name}") }, entry.content()?));
            }
        }
        if files.is_empty() {
            return Err(StoreError::Failed("There are no parts in this archive".into()));
        }
        if !self.write_files(&files, "The project").await? {
            return Ok(());
        }
        let library = self.editor.peek().library().clone();
        let parts = files.into_iter().filter_map(|(home, _)| Some((library.document(&home.key())?.clone(), home)));
        let parts: Vec<(Document, Home)> = parts.collect();
        let used = |(document, home): &(Document, Home)| {
            let own = home.key();
            uses(&library, document).filter(|file| *file != own).collect::<Vec<_>>()
        };
        let used: BTreeSet<FileKey> = parts.iter().flat_map(used).collect();
        let shown = parts.into_iter().filter(|(_, home)| !used.contains(&home.key()));
        shown.for_each(|(document, home)| self.show_file(home, document));
        Ok(())
    }

    /// Opens a file of a project or a library.
    pub async fn open_file(mut self, file: FileKey) {
        let open = self.editor.peek().find_open(&file);
        if let Some(open) = open {
            return self.editor.write().show(open);
        }
        if window::asks(self, || Errand::Open(file.clone())) {
            return;
        }
        let shelves = self.shelves.peek().clone();
        if let Some(content) = self.report(shelves.read(&file).await) {
            self.show_file(shelves.home(&file), Document::read(&content));
        }
    }

    /// Opens a file again that was open before, wherever it was. One of a project is opened there.
    pub async fn open_again(self, project: String, home: Home) {
        if window::asks(self, || Errand::OpenAgain(project.clone(), home.clone())) {
            return;
        }
        if home.layer == Layer::Project && project != self.editor.peek().project {
            self.switch_project(project.clone()).await;
            if self.editor.peek().project != project {
                return;
            }
        }
        if home.layer != Layer::Beside {
            return self.open_file(home.key()).await;
        }
        let Some(file) = Picked::file(&home.path).await else {
            return self.fail(format!("The browser has forgotten where {} is. Open it again", home.name()));
        };
        // The press that led here lets the browser ask.
        if device::is_allowed(&file, true).await
            && let Some(content) = self.report(device::read(&file).await)
        {
            self.open_chosen(Chosen { name: home.name().to_owned(), content, handle: Some(file) }).await;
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
        for part in &parts {
            let is_draft = self.editor.peek().get(*part).is_some_and(Part::is_draft);
            let is_saved = if is_draft {
                // Nobody has chosen its name yet.
                self.editor.write().show(*part);
                match self.fill("save-as").await {
                    Some(done) => Box::pin(self.finish(done)).await,
                    None => false,
                }
            } else {
                let saved = self.save_one(*part).await;
                self.report(saved.map_err(|error| format!("{} isn't saved: {error}", self.name(*part)))) == Some(true)
            };
            if !is_saved {
                return false;
            }
        }
        match parts.len() {
            0 => {}
            1 => self.say("Saved"),
            count => self.say(format!("Saved {count} parts")),
        }
        true
    }

    async fn save_one(mut self, part: PartId) -> Result<bool, StoreError> {
        let mut replaced = Vec::new();
        loop {
            let Some(saving) = self.editor.peek().saving(part) else { return Ok(true) };
            let saving = saving.anyway(replaced.iter().cloned());
            let shelves = self.shelves.peek().clone();
            if shelves.writable(saving.home.layer).is_none() {
                if saving.home.layer == Layer::Project {
                    return Err(StoreError::Failed("There is no project yet".into()));
                }
                let text = "Files of the library stay as they are. The project gets a version of its own.";
                if self.ask("Take it into the project?", text, &["Take it", "Cancel"]).await != Some(0) {
                    return Ok(false);
                }
                self.editor.write().rename(part, Home { layer: Layer::Project, path: saving.home.path })?;
                continue;
            }
            let (home, there) = match shelves.save(&saving).await {
                Ok(Saved::Written) => {
                    self.editor.write().note_written(&saving);
                    self.note_recent(&saving.home);
                    return Ok(true);
                }
                Ok(Saved::Changed(home, there)) => (home, there),
                // The allowance for a folder ends with the page. Another press can renew it.
                Err(StoreError::Forbidden(_)) if self.allow(shelves.writable(saving.home.layer)).await => continue,
                Err(error) => return Err(error),
            };
            // It may have been saved by itself meanwhile.
            if self.editor.peek().saving(part).is_some_and(|saving| saving.may_replace(&home, &there)) {
                continue;
            }
            let (name, is_own) = (home.name(), saving.is_own(&home));
            let (title, text, answers): (_, _, &[&str]) = if is_own {
                let text = "Another program has written the file since you opened it.";
                (format!("{name} was changed elsewhere"), text, &["Keep mine", "Take the other version", "Cancel"])
            } else {
                let text = "There is a file with this name and other content.";
                (format!("Replace {name}?"), text, &["Replace", "Cancel"])
            };
            match self.ask(&title, text, answers).await {
                Some(0) => replaced.push(there),
                Some(1) if is_own => {
                    let taken = self.change(|editor| {
                        editor.note_saved(part, home, there);
                        editor.revert(part)
                    });
                    self.say_done("This is the other version");
                    return Ok(taken.is_some());
                }
                _ => return Ok(false),
            }
        }
    }

    /// Asks the browser to let this program use a folder again. Says no if it isn't about that.
    async fn allow(self, place: Option<&Place>) -> bool {
        let Some(Place::Folder(Folder(folder))) = place else { return false };
        !device::is_allowed(folder, false).await && self.allow_folder(folder).await
    }

    /// Whether a folder may be used, after asking if it was allowed before. The press on the answer is what the browser
    /// wants to see.
    pub async fn allow_folder(self, folder: &FileSystemDirectoryHandle) -> bool {
        let title = format!("Use the folder “{}” again?", folder.name());
        let text = "The browser forgets it when the page is closed.";
        device::is_allowed(folder, false).await
            || self.ask(&title, text, &["Allow", "Cancel"]).await == Some(0) && device::is_allowed(folder, true).await
    }

    /// Asks what to do with parts that aren't saved, one after the other. The files of a review go without a question.
    /// Says whether to go on.
    pub async fn settle(self, parts: &[PartId]) -> bool {
        for part in parts {
            let is_changed = self.editor.peek().changed().any(|changed| changed.id() == *part);
            if !is_changed || self.is_reviewed(*part) {
                continue;
            }
            let title = format!("Save changes to {}?", self.name(*part));
            match self.ask(&title, "Without saving they are gone.", &["Save", "Don't save", "Cancel"]).await {
                Some(0) if Box::pin(self.save(vec![*part])).await => {}
                Some(1) => {}
                _ => return false,
            }
        }
        true
    }

    /// Closes a part, after asking about what isn't saved.
    pub async fn close(mut self, part: PartId) -> bool {
        if window::asks(self, || Errand::Close(part)) {
            return true;
        }
        let may_close = self.settle(&[part]).await;
        if may_close {
            self.editor.write().close(part);
        }
        may_close
    }

    /// A part to give away, and the files around it.
    fn given(self, part: PartId) -> Option<(Home, Document, Arc<Library>)> {
        let editor = self.editor.peek();
        let part = editor.get(part)?;
        Some((part.home().clone(), part.document().clone(), Arc::clone(editor.library())))
    }

    /// Gives the user a part with everything it needs, in an archive with this name. Without one, a part that needs
    /// nothing else stays a single file.
    pub async fn export(self, part: PartId, name: Option<String>) {
        let Some((home, document, library)) = self.given(part) else { return };
        let shelves = self.shelves.peek().clone();
        let archive = shelves.archive(&library, &home, &document).await;
        let (name, content) = match name {
            Some(name) => (name, archive.content),
            None if archive.files == 1 => (home.name().to_owned(), file_content(&document)),
            None => (format!("{}.zip", home.name().trim_end_matches(".dat")), archive.content),
        };
        device::download(&name, &content);
        let missing: Vec<&str> = archive.missing.keys().map(String::as_str).collect();
        if missing.is_empty() {
            self.say(format!("{name} is with your downloads"));
        } else {
            self.fail(format!("{name} is with your downloads, but these files don't exist: {}", missing.join(", ")));
        }
    }

    /// Copies a part to the unofficial library.
    pub async fn copy_to_unofficial(self, part: PartId, with: Copying) {
        let Some((home, document, library)) = self.given(part) else { return };
        let shelves = self.shelves.peek().clone();
        let copies = shelves.copies(&library, &home, &document, with).await;
        if self.report(self.write_files(&copies, "The unofficial library").await) == Some(true) {
            let count = copies.len();
            self.say(format!("{count} file{} copied to the unofficial library", if count == 1 { "" } else { "s" }));
        }
    }
}

/// What the header of a part says it is.
fn kind_of(document: &Document) -> Kind {
    document.lines().take(10).find_map(|line| Kind::of_header(line.text())).unwrap_or(Kind::Part)
}
