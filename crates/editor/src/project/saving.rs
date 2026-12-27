use ldraw::Document;

use super::Home;
use crate::{PartId, Store, StoreError};

/// A part as a file: UTF-8, every line with `\r\n` at its end, and no more than was written behind the last one.
pub fn file_content(document: &Document) -> Vec<u8> {
    let mut lines: Vec<&str> = document.lines().map(|line| line.text()).collect();
    if lines.last().is_some_and(|line| line.trim_ascii().is_empty()) && lines.len() > 1 {
        lines.pop();
    }
    lines.iter().flat_map(|line| line.bytes().chain(*b"\r\n")).collect()
}

/// Writing a part into its file, prepared by [`Editor::saving`](crate::Editor::saving).
#[derive(Clone, Debug)]
pub struct Saving {
    /// The part.
    pub part: PartId,
    /// Where it goes.
    pub home: Home,
    /// Where it was before, if it got another name since.
    pub old: Option<Home>,
    /// What is written.
    pub document: Document,
    /// What the file said the last time somebody looked.
    pub(crate) known: Option<Document>,
}

/// What came of a [`Saving`].
#[derive(Clone, Debug)]
pub enum Saved {
    /// The file has the part now.
    Written,
    /// Another program has written the file. It says this, and nothing was changed.
    Changed(Document),
}

impl Saving {
    /// Writes the file, unless another program has changed it. If the part had another name, the old file goes only
    /// after the new one is there.
    pub async fn run<S: Store>(&self, to: &S, from: Option<&S>) -> Result<Saved, StoreError> {
        let content = file_content(&self.document);
        match to.read(&self.home.path).await {
            Ok(there) if there == content => {}
            Ok(there) if !self.is_known(&there) => return Ok(Saved::Changed(Document::read(&there))),
            Ok(_) | Err(StoreError::Missing(_)) => to.write(&self.home.path, &content).await?,
            Err(error) => return Err(error),
        }
        if let (Some(old), Some(from)) = (&self.old, from) {
            match from.remove(&old.path).await {
                Ok(()) | Err(StoreError::Missing(_)) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(Saved::Written)
    }

    /// Whether a file says what it said the last time, whatever its lines end with.
    fn is_known(&self, there: &[u8]) -> bool {
        self.known.as_ref().is_some_and(|known| file_content(known) == file_content(&Document::read(there)))
    }

    /// Whether nothing is known about the file there.
    pub const fn is_first(&self) -> bool {
        self.known.is_none()
    }

    /// The same, but whatever another program wrote is replaced.
    pub fn anyway(mut self, there: Document) -> Self {
        self.known = Some(there);
        self
    }
}
