use std::sync::Arc;

use ldraw::{Document, Edit, FileKey, Kind, Layer};
use tools::Select;

use super::{Home, News, Saving, check_name, difference, file_content, renamed, spread};
use crate::{Editor, Part, PartId, Problem, Step};

/// What drafts are called: `draft-1.dat`, `draft-2.dat` and so on.
const DRAFT: &str = "draft-";

/// Whether the program made up this name.
pub fn is_draft(name: &str) -> bool {
    let number = name.strip_prefix(DRAFT).and_then(|name| name.strip_suffix(".dat"));
    number.is_some_and(|number| number.parse::<u32>().is_ok())
}

impl Editor {
    /// Adds a part and shows it.
    pub(crate) fn add(&mut self, home: Home, is_saved: bool, document: Document) -> PartId {
        self.opened += 1;
        let id = PartId(self.opened);
        tracing::debug!(?id, lines = document.len(), is_saved, "opened a part");
        self.parts.push(Part::new(id, home, is_saved, document));
        self.show(id);
        id
    }

    fn find_open(&self, file: &FileKey) -> Option<PartId> {
        self.parts.iter().find(|part| part.file() == Some(file)).map(Part::id)
    }

    /// Opens a file and shows it. If it is open already, it stays as it is.
    pub fn open_at(&mut self, home: Home, document: Document) -> PartId {
        if let Some(open) = self.find_open(&home.key()) {
            self.show(open);
            return open;
        }
        self.add(home, true, document)
    }

    /// Adds a part that isn't in a file yet and shows it.
    pub fn create(&mut self, home: Home, document: Document) -> Result<PartId, Problem> {
        self.check_free(&home)?;
        let file = home.key();
        self.update_library(|library| library.insert(file, document.clone()));
        Ok(self.add(home, false, document))
    }

    /// Whether no file of a library or a project has this name.
    fn check_free(&self, home: &Home) -> Result<(), Problem> {
        check_name(home.name())?;
        let path = home.key().path;
        let layers = [Layer::Project, Layer::Unofficial, Layer::Official];
        let is_taken = layers.iter().any(|layer| {
            let file = FileKey { layer: *layer, path: Arc::clone(&path) };
            self.library().title(&file).is_some() || self.find_open(&file).is_some()
        });
        if is_taken { Err(Problem::NameTaken(home.name().to_owned())) } else { Ok(()) }
    }

    /// The first draft name that nobody uses.
    pub(crate) fn free_draft(&self) -> Option<Home> {
        let homes = (1..=1000).map(|number| Home::new(Layer::Project, Kind::Part, &format!("{DRAFT}{number}.dat")));
        homes.into_iter().find(|home| self.check_free(home).is_ok())
    }

    fn open_part(&mut self, id: PartId) -> Result<&mut Part, Problem> {
        self.parts.iter_mut().find(|part| part.id() == id).ok_or(Problem::NoPart)
    }

    /// Gives a part another name or place. Its header follows, and its file as soon as it is saved.
    pub fn rename(&mut self, id: PartId, home: Home) -> Result<(), Problem> {
        let part = self.open_part(id)?;
        let (old, file) = (part.home().key(), home.key());
        // Some systems take names that differ only in capitals for the same file.
        if file == old {
            return Ok(());
        }
        // An own version of a library's file may have its name.
        if file.path != old.path {
            self.check_free(&home)?;
        }
        let part = self.open_part(id)?;
        let edit = renamed(part.document(), home.kind(), home.name());
        part.move_to(home);
        // The file of another layer stays there and says what it said.
        let left = part.saved().filter(|saved| saved.layer != file.layer).and_then(|_| part.saved_document()).cloned();
        self.edit_part(id, &edit, Step::New)?;
        let document = self.open_part(id)?.document().clone();
        self.update_library(|library| {
            match left {
                Some(document) => library.insert(old, document),
                None => library.remove(&old),
            }
            library.insert(file, document);
        });
        Ok(())
    }

    /// Opens a copy of a part under another name. The part itself stays as it is.
    pub fn copy_as(&mut self, id: PartId, home: Home) -> Result<PartId, Problem> {
        let document = self.open_part(id)?.document().clone();
        let edit = renamed(&document, home.kind(), home.name());
        let document = document.apply(&edit).map(|applied| applied.document).unwrap_or(document);
        self.create(home, document)
    }

    /// Changes a part that isn't necessarily the one that is worked on.
    pub(crate) fn edit_part(&mut self, id: PartId, edit: &Edit, step: Step) -> Result<(), Problem> {
        let active = self.active;
        self.active = self.parts.iter().position(|part| part.id() == id).ok_or(Problem::NoPart)?;
        let result = self.edit(edit, Select::Same, step);
        self.active = active;
        result
    }

    /// Lets a part say what another document says, as one step that can be undone.
    pub fn replace(&mut self, id: PartId, document: &Document) -> Result<(), Problem> {
        let edit = difference(self.open_part(id)?.document(), document);
        self.edit_part(id, &edit, Step::New)
    }

    /// Puts the blocks of the shown part that begin with `0 !LPE INLINE` into the files they are made from, which are
    /// open then. A file that doesn't exist is made only if `makes_new` says so. Answers how many files changed, and
    /// the lines of the blocks that can't be read.
    pub fn update_subfiles(&mut self, makes_new: bool) -> Result<(usize, Vec<usize>), Problem> {
        let part = self.part().ok_or(Problem::NoPart)?;
        let (id, layer) = (part.id(), part.home().layer);
        let layer = if layer == Layer::Official { Layer::Project } else { layer };
        let (files, wrong) = spread(part.document());
        let mut changed = 0;
        for (path, document) in files {
            let path = if layer == Layer::Beside { path.rsplit('/').next().unwrap_or(&path).to_owned() } else { path };
            let home = Home { layer, path };
            let file = home.key();
            let known = self.library().document(&file).cloned();
            if known.as_ref() == Some(&document) {
                continue;
            }
            match (self.find_open(&file), known) {
                (Some(open), _) => self.replace(open, &document)?,
                (None, Some(known)) => {
                    let open = self.add(home, true, known);
                    self.replace(open, &document)?;
                }
                (None, None) if makes_new => drop(self.add(home, false, document.clone())),
                (None, None) => continue,
            }
            self.update_library(|library| library.insert(file, document));
            changed += 1;
        }
        self.show(id);
        Ok((changed, wrong))
    }

    /// Closes a part, with everything in it that isn't saved.
    pub fn close(&mut self, id: PartId) {
        let Some(at) = self.parts.iter().position(|part| part.id() == id) else { return };
        let part = self.parts.remove(at);
        // What isn't saved is gone, so others don't see it any more either.
        let (file, saved) = (part.home().key(), part.saved().map(Home::key));
        let document = part.saved_document().cloned();
        self.update_library(|library| {
            library.remove(&file);
            if let (Some(saved), Some(document)) = (saved, document)
                && saved.layer != Layer::Beside
            {
                library.insert(saved, document);
            }
        });
        if at < self.active || self.active == self.parts.len() {
            self.active = self.active.saturating_sub(1);
        }
    }

    /// Moves a part to another position among the open ones.
    pub fn move_part(&mut self, id: PartId, to: usize) {
        let shown = self.part().map(Part::id);
        if let Some(at) = self.parts.iter().position(|part| part.id() == id) {
            let part = self.parts.remove(at);
            self.parts.insert(to.min(self.parts.len()), part);
        }
        self.active = self.parts.iter().position(|part| Some(part.id()) == shown).unwrap_or_default();
    }

    /// What has to be written so that the file of a part has what the part says now.
    pub fn saving(&self, id: PartId) -> Option<Saving> {
        let part = self.parts.iter().find(|part| part.id() == id)?;
        let saved = part.saved();
        let is_there = saved == Some(part.home());
        Some(Saving {
            part: id,
            home: part.home().clone(),
            // In another layer it is a version of its own.
            old: saved.filter(|old| !is_there && old.layer == part.home().layer).cloned(),
            document: part.document().clone(),
            known: part.saved_document().filter(|_| is_there).cloned(),
        })
    }

    /// Notes that a part was written.
    pub fn note_written(&mut self, saving: &Saving) {
        if let Some(part) = self.parts.iter_mut().find(|part| part.id() == saving.part) {
            part.note_saved(saving.home.clone(), saving.document.clone());
        }
    }

    /// Notes that the file of a part has this content now.
    pub fn note_saved(&mut self, id: PartId, document: Document) {
        if let Some(part) = self.parts.iter_mut().find(|part| part.id() == id) {
            part.note_saved(part.home().clone(), document);
        }
    }

    /// Takes what the file of a part says now, after another program may have changed it. A part with changes of its own
    /// keeps them, and saving asks what to do. Without a file it isn't saved any more. Says whether both changed.
    pub fn note_file(&mut self, id: PartId, there: Option<&Document>) -> Result<bool, Problem> {
        let part = self.open_part(id)?;
        let Some(there) = there else {
            part.note_gone();
            return Ok(true);
        };
        if part.saved_document().is_none_or(|known| file_content(known) == file_content(there)) {
            return Ok(false);
        }
        if part.is_changed() {
            return Ok(true);
        }
        self.replace(id, there)?;
        let part = self.open_part(id)?;
        part.note_saved(part.home().clone(), part.document().clone());
        Ok(false)
    }

    /// Notes what is new and what is gone in the folders, and that the content of all files that anybody may write has
    /// to be read again. Open parts keep what they say.
    pub fn note_news(&mut self, news: &News, layers: &[Layer]) {
        let open: Vec<(FileKey, Document)> =
            self.parts.iter().map(|part| (part.home().key(), part.document().clone())).collect();
        self.update_library(|library| {
            news.gone.iter().for_each(|file| library.remove(file));
            news.new.iter().for_each(|file| library.list(file.clone()));
            let old: Vec<FileKey> =
                library.contents().map(|(file, _)| file).filter(|file| layers.contains(&file.layer)).cloned().collect();
            old.iter().for_each(|file| library.unload(file));
            open.into_iter().for_each(|(file, document)| library.insert(file, document));
        });
    }
}
