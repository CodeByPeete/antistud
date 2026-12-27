use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use crate::{Command, Editor, Viewing};

/// What the user has chosen and what is still there the next time. Whatever a stored version doesn't know gets its
/// usual value.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The keys of commands by their id, where they differ from the usual ones.
    pub keys: BTreeMap<String, Vec<String>>,
    /// How the user looks at parts and works on them.
    #[serde(deserialize_with = "repaired")]
    pub viewing: Viewing,
    /// Arrangements of the page that have a name.
    pub layouts: Vec<SavedLayout>,
    /// Whether the user was told what the look of the LDraw standard needs.
    pub knows_standard: bool,
}

/// An arrangement of the page that was kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedLayout {
    /// What it is called.
    pub name: String,
    /// The views and places. The rest of it isn't used.
    #[serde(deserialize_with = "repaired")]
    pub viewing: Viewing,
}

fn repaired<'de, D: Deserializer<'de>>(from: D) -> Result<Viewing, D::Error> {
    Viewing::deserialize(from).map(Viewing::repaired)
}

impl Settings {
    /// Keeps an arrangement under the first name that is free.
    pub fn save_layout(&mut self, viewing: &Viewing) {
        let is_free = |name: &String| self.layouts.iter().all(|layout| layout.name != *name);
        let name = (1..).map(|number| format!("My layout {number}")).find(is_free).unwrap_or_default();
        self.layouts.push(SavedLayout { name, viewing: viewing.clone() });
    }

    /// The keys for a command.
    pub fn keys(&self, command: &Command) -> Vec<&str> {
        match self.keys.get(command.id) {
            Some(own) => own.iter().map(String::as_str).collect(),
            None => command.keys.to_vec(),
        }
    }

    /// Which command these keys stand for. Some keys do something else while something is held, so the first one that
    /// would do something now counts.
    pub fn command(&self, keys: &str, editor: &Editor) -> Option<Command> {
        let mut all = crate::commands().filter(|command| self.keys(command).contains(&keys)).peekable();
        let first = all.peek().copied();
        all.find(|command| command.is_ready(editor)).or(first)
    }
}
