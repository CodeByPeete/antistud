use serde::{Deserialize, Serialize};
use viewport::Camera;

use crate::{Aim, Display, Span};

/// How the user looks at parts: what is shown, from where, and how the page is arranged. It says nothing about the
/// parts themselves.
#[derive(Clone, Debug, PartialEq)]
pub struct Viewing {
    /// From where the part is seen, for each view.
    pub cameras: Vec<Camera>,
    /// What is shown of a part.
    pub display: Display,
    /// What the pointer selects.
    pub aim: Aim,
    /// How far a drag jumps, in units of a part.
    pub snap: f64,
    /// Which places of the page are open.
    pub places: Places,
    /// What the place of the text shows.
    pub writing: Writing,
}

/// What the place of the text shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Writing {
    /// Which side of what is written.
    pub tab: Tab,
    /// The how manieth search for text this is, if one is open.
    pub search: Option<u32>,
    /// What the page has to show next. It forgets this once it is done.
    pub show: Option<Show>,
}

/// The sides of what is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    /// The lines.
    #[default]
    Text,
    /// What the first lines tell about the part.
    Header,
    /// What is wrong.
    Problems,
}

/// Some text that is to be selected and seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Show {
    /// Where it is.
    pub span: Span,
    /// Where the keys go then.
    pub keys: Keys,
}

/// Where the keys go when some text is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keys {
    /// Where they went before.
    Stay,
    /// To the text.
    Text,
    /// To the text, with a list of what can be written there.
    Suggestions,
}

impl Show {
    /// The start of a line.
    pub const fn line(line: usize) -> Self {
        Self { span: Span::at(line, 0), keys: Keys::Text }
    }
}

/// Which places of the page are open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Places {
    /// The left side, with what can be taken from.
    pub left: bool,
    /// The right side, with what can be changed.
    pub right: bool,
    /// The text.
    pub text: bool,
    /// Whether the right side shows the tools and not the selection.
    pub tools: bool,
    /// How large the text is, up to [`Places::LARGEST_TEXT`].
    pub text_size: u8,
}

impl Places {
    /// The largest size of the text.
    pub const LARGEST_TEXT: u8 = 2;
}

impl Default for Viewing {
    fn default() -> Self {
        Self {
            cameras: vec![Camera::turned(30.0, 25.0)],
            display: Display::default(),
            aim: Aim::Faces,
            snap: 1.0,
            places: Places::default(),
            writing: Writing::default(),
        }
    }
}

impl Default for Places {
    fn default() -> Self {
        Self { left: true, right: true, text: true, tools: false, text_size: 0 }
    }
}
