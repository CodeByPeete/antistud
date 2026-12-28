use std::fmt;

use ldraw::{FileKey, Kind, Layer};
use serde::{Deserialize, Serialize};

/// Where the file of a part is.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Home {
    /// Which library it belongs to.
    pub layer: Layer,
    /// The path from there, as it is spelled.
    pub path: String,
}

/// The folder of picture files in a layer.
const PICTURES: &str = "parts/textures";

impl Home {
    /// The place of a file with this name and kind.
    pub fn new(layer: Layer, kind: Kind, name: &str) -> Self {
        Self { layer, path: kind.path(name) }
    }

    /// The place of a picture file with this name.
    pub fn picture(layer: Layer, name: &str) -> Self {
        Self { layer, path: format!("{PICTURES}/{name}") }
    }

    /// How others find it.
    pub fn key(&self) -> FileKey {
        FileKey::new(self.layer, &self.path)
    }

    /// The name of the file, without folders.
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    /// The name that people see. Among files with the same one that the user chose alone, it has a number.
    pub fn label(&self) -> String {
        match self.path.split_once('/') {
            Some((number, name)) if self.layer == Layer::Beside => format!("{name} ({number})"),
            _ => self.name().to_owned(),
        }
    }

    /// What its folder says it is. A file in no known folder counts as a part.
    pub fn kind(&self) -> Kind {
        Kind::of_path(&self.path).unwrap_or(Kind::Part)
    }

    /// Its path in a library: that of its folder, or of a part if its folder says nothing.
    pub fn usual_path(&self) -> String {
        if Kind::of_path(&self.path).is_some() { self.path.clone() } else { Kind::Part.path(self.name()) }
    }

    /// Whether it is in one of the folders where others find it.
    pub fn is_in_place(&self) -> bool {
        self.layer == Layer::Beside || Kind::of_path(&self.path).is_some()
    }
}

/// Why a file or a project can't have this name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WrongName {
    /// It is empty.
    Empty,
    /// Some system can't have files with this name.
    NotAllowed(String),
}

impl fmt::Display for WrongName {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => out.write_str("Type a name"),
            Self::NotAllowed(name) => write!(out, "“{name}” can't be a name on every computer"),
        }
    }
}

impl std::error::Error for WrongName {}

/// Checks that a file or folder with this name can be made on every system.
pub fn check_name(name: &str) -> Result<(), WrongName> {
    const DEVICES: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];
    let shown = name.get(..name.len().saturating_sub(4)).filter(|_| name.to_ascii_lowercase().ends_with(".dat"));
    if shown.unwrap_or(name).trim_matches(|c: char| c == '.' || c.is_whitespace()).is_empty() {
        return Err(WrongName::Empty);
    }
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_ascii_uppercase();
    let is_port = ["COM", "LPT"]
        .iter()
        .any(|port| stem.strip_prefix(port).is_some_and(|number| number.len() == 1 && ("1"..="9").contains(&number)));
    let is_wrong = name.contains(|c: char| c.is_control() || "<>:\"/\\|?*".contains(c))
        || name.ends_with([' ', '.'])
        || name.len() > 200
        || is_port
        || DEVICES.contains(&&*stem);
    if is_wrong { Err(WrongName::NotAllowed(name.to_owned())) } else { Ok(()) }
}
