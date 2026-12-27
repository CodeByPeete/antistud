use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use ldraw::{Author, Limits};

use crate::{Command, Group, Places};

/// What the user has chosen and what is still there the next time. Whatever a stored version doesn't know gets its
/// usual value.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The keys of commands by their id, where they differ from the usual ones.
    pub keys: BTreeMap<String, Vec<String>>,
    /// Which places of the page are open.
    pub places: Places,
    /// How much a quad may be bent.
    pub limits: Limits,
    /// Who makes the parts.
    pub author: Author,
}

impl Settings {
    /// The keys for a command.
    pub fn keys(&self, command: &Command) -> Vec<&str> {
        match self.keys.get(command.id) {
            Some(own) => own.iter().map(String::as_str).collect(),
            None => command.keys.to_vec(),
        }
    }

    /// Which command these keys stand for outside of the text.
    pub fn command(&self, keys: &str) -> Option<Command> {
        self.commands(keys).find(|command| command.group != Group::Text)
    }

    /// Which command for the text these keys stand for.
    pub fn text_command(&self, keys: &str) -> Option<Command> {
        self.commands(keys).find(|command| command.group == Group::Text)
    }

    fn commands(&self, keys: &str) -> impl Iterator<Item = Command> {
        crate::commands().filter(move |command| self.keys(command).contains(&keys))
    }
}
