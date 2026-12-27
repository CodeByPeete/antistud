use std::fmt;

/// A place with files. The page has one for a folder the user picked and one for the browser's own storage; the
/// command line has the disk.
///
/// Paths use `/` and start at the place itself. Nothing outside of it can be reached.
#[allow(async_fn_in_trait, reason = "each program has one thread for this and knows its stores")]
pub trait Store {
    /// All files in it, with folders in front of their names.
    async fn list(&self) -> Result<Vec<String>, StoreError>;

    /// The content of a file.
    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError>;

    /// Creates or replaces a file. If it fails, the old content is still there.
    async fn write(&self, path: &str, content: &[u8]) -> Result<(), StoreError>;

    /// Removes a file.
    async fn remove(&self, path: &str) -> Result<(), StoreError>;
}

/// Why a [`Store`] couldn't do something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// There is no such file.
    Missing(String),
    /// The user or the system doesn't allow it.
    Forbidden(String),
    /// Something else went wrong; this is what the system says.
    Failed(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(path) => write!(out, "{path} doesn't exist"),
            Self::Forbidden(path) => write!(out, "{path} may not be used"),
            Self::Failed(why) => out.write_str(why),
        }
    }
}

impl std::error::Error for StoreError {}
