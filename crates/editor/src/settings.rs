use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Command, Places};

/// What the user has chosen and what is still there the next time. Whatever a stored version doesn't know gets its
/// usual value.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The keys of commands by their id, where they differ from the usual ones.
    pub keys: BTreeMap<String, Vec<String>>,
    /// Which places of the page are open.
    pub places: Places,
}

impl Settings {
    /// The keys for a command.
    pub fn keys(&self, command: &Command) -> Vec<&str> {
        match self.keys.get(command.id) {
            Some(own) => own.iter().map(String::as_str).collect(),
            None => command.keys.to_vec(),
        }
    }

    /// Which command these keys stand for.
    pub fn command(&self, keys: &str) -> Option<Command> {
        crate::commands().find(|command| self.keys(command).contains(&keys))
    }
}
