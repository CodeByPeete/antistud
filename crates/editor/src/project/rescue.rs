use std::collections::{BTreeMap, HashMap};

use ldraw::Document;
use serde::{Deserialize, Serialize};

use super::{Home, Splice, spliced, splices};
use crate::{Editor, Part, PartId, Store, StoreError};

/// Keeps a copy of everything that isn't saved, so that nothing is lost if the program ends at any moment.
///
/// For each changed part there is a file with all of it, and one for each change since then. They are written one after
/// the other, so whatever is there fits together. A saved or closed part has no copy.
#[derive(Debug)]
pub struct Safety {
    session: String,
    kept: HashMap<PartId, Kept>,
}

#[derive(Debug)]
struct Kept {
    document: Document,
    home: Home,
    /// Goes up whenever all of the part is written again.
    round: u32,
    /// How many changes were written since then.
    changes: u32,
}

/// The beginning of a file with all of a part, in front of its text.
#[derive(Serialize, Deserialize)]
struct Head {
    home: Home,
    is_new: bool,
}

/// A part that was not saved when a program ended.
#[derive(Clone, Debug)]
pub struct Rescued {
    /// Where its file is.
    pub home: Home,
    /// Whether it never had a file.
    pub is_new: bool,
    /// The part with all changes.
    pub document: Document,
}

/// After so many changes all of a part is written again.
const MOST_CHANGES: u32 = 400;

impl Safety {
    /// Keeps copies under the name of a session, which no other running program may use.
    pub fn new(session: impl Into<String>) -> Self {
        Self { session: session.into(), kept: HashMap::new() }
    }

    /// Writes whatever changed since the last time. Call it again after it is done if something changed meanwhile.
    pub async fn keep<S: Store>(&mut self, parts: &[Unsaved], store: &S) -> Result<(), StoreError> {
        let gone: Vec<PartId> =
            self.kept.keys().filter(|id| !parts.iter().any(|part| part.id == **id)).copied().collect();
        for id in gone {
            if let Some(kept) = self.kept.remove(&id) {
                self.forget(id, &kept, store).await?;
            }
        }
        for part in parts {
            let kept = self.kept.get(&part.id);
            if kept.is_some_and(|kept| kept.document.is_same(&part.document) && kept.home == part.home) {
                continue;
            }
            // If something fails, nothing counts as kept, and the next time all of the part is written.
            let next = self.kept.remove(&part.id).filter(|kept| kept.home == part.home && kept.changes < MOST_CHANGES);
            let kept = match next {
                Some(kept) => self.keep_change(part, kept, store).await?,
                None => self.keep_all(part, store).await?,
            };
            self.kept.insert(part.id, kept);
        }
        Ok(())
    }

    fn path(&self, id: PartId, round: u32, change: u32) -> String {
        format!("{}/{}-{round}-{change}", self.session, id.0)
    }

    async fn keep_all<S: Store>(&self, part: &Unsaved, store: &S) -> Result<Kept, StoreError> {
        let own = format!("{}/{}-", self.session, part.id.0);
        let old: Vec<String> = store.list().await?.into_iter().filter(|path| path.starts_with(&own)).collect();
        let rounds = old.iter().filter_map(|path| Some(numbers(path)?[1]));
        let round = rounds.max().map_or(0, |round| round + 1);
        let head = Head { home: part.home.clone(), is_new: part.is_new };
        let mut content = serde_json::to_vec(&head).map_err(|error| StoreError::Failed(error.to_string()))?;
        content.push(b'\n');
        content.extend(part.document.write());
        store.write(&self.path(part.id, round, 0), &content).await?;
        for path in old {
            store.remove(&path).await?;
        }
        Ok(Kept { document: part.document.clone(), home: part.home.clone(), round, changes: 0 })
    }

    async fn keep_change<S: Store>(&self, part: &Unsaved, mut kept: Kept, store: &S) -> Result<Kept, StoreError> {
        let splices = splices(&kept.document, &part.document);
        let content = serde_json::to_vec(&splices).map_err(|error| StoreError::Failed(error.to_string()))?;
        store.write(&self.path(part.id, kept.round, kept.changes + 1), &content).await?;
        kept.changes += 1;
        kept.document = part.document.clone();
        Ok(kept)
    }

    /// The file with all of the part goes first, since the others mean nothing without it.
    async fn forget<S: Store>(&self, id: PartId, kept: &Kept, store: &S) -> Result<(), StoreError> {
        for change in 0..=kept.changes {
            store.remove(&self.path(id, kept.round, change)).await?;
        }
        Ok(())
    }

    /// What a session left behind.
    pub async fn rescue<S: Store>(store: &S, session: &str) -> Result<Vec<Rescued>, StoreError> {
        let paths = store.list().await?.into_iter().filter(|path| path.split('/').next() == Some(session));
        let mut parts: BTreeMap<u32, BTreeMap<u32, BTreeMap<u32, String>>> = BTreeMap::new();
        for path in paths {
            if let Some([part, round, change]) = numbers(&path) {
                parts.entry(part).or_default().entry(round).or_default().insert(change, path);
            }
        }
        let mut found = Vec::new();
        for rounds in parts.into_values() {
            // The latest round that begins with all of the part.
            for changes in rounds.into_values().rev() {
                if let Some(rescued) = rescue_round(store, &changes).await? {
                    found.push(rescued);
                    break;
                }
            }
        }
        Ok(found)
    }

    /// Throws away what a session left behind.
    pub async fn discard<S: Store>(store: &S, session: &str) -> Result<(), StoreError> {
        for path in store.list().await?.into_iter().filter(|path| path.split('/').next() == Some(session)) {
            store.remove(&path).await?;
        }
        Ok(())
    }
}

/// The names of all sessions that left something behind or still run.
pub fn sessions(paths: &[String]) -> Vec<String> {
    let mut names: Vec<String> = paths.iter().filter_map(|path| Some(path.split_once('/')?.0.to_owned())).collect();
    names.dedup();
    names
}

fn numbers(path: &str) -> Option<[u32; 3]> {
    let mut numbers = path.rsplit('/').next()?.split('-').map(str::parse);
    Some([numbers.next()?.ok()?, numbers.next()?.ok()?, numbers.next()?.ok()?])
}

async fn rescue_round<S: Store>(store: &S, changes: &BTreeMap<u32, String>) -> Result<Option<Rescued>, StoreError> {
    let Some(first) = changes.get(&0) else { return Ok(None) };
    let content = store.read(first).await?;
    let Some(end) = content.iter().position(|byte| *byte == b'\n') else { return Ok(None) };
    let Ok(Head { home, is_new }) = serde_json::from_slice(&content[..end]) else { return Ok(None) };
    let mut document = Document::read(&content[end + 1..]);
    for path in (1..).map_while(|change| changes.get(&change)) {
        let content = store.read(path).await?;
        let Ok(splices) = serde_json::from_slice::<Vec<Splice>>(&content) else { break };
        let Ok(applied) = document.apply(&spliced(&document, &splices)) else { break };
        document = applied.document;
    }
    Ok(Some(Rescued { home, is_new, document }))
}

/// A part of which a copy is needed.
#[derive(Clone, Debug)]
pub struct Unsaved {
    id: PartId,
    home: Home,
    is_new: bool,
    document: Document,
}

impl Editor {
    /// All parts with something that isn't in a file, for [`Safety::keep`].
    pub fn unsaved(&self) -> Vec<Unsaved> {
        let changed = self.parts().iter().filter(|part| part.is_changed() && !part.is_untouched());
        let unsaved = |part: &Part| Unsaved {
            id: part.id(),
            home: part.home().clone(),
            is_new: part.is_new(),
            document: part.document().clone(),
        };
        changed.map(unsaved).collect()
    }
}
