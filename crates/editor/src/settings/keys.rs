use std::fmt;

use super::Settings;
use crate::{Command, commands};

/// Keys that always do the same: they move what is selected, type a colour number or leave a place.
const RESERVED: &[&str] = &[
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "Num0",
    "Num1",
    "Num2",
    "Num3",
    "Num4",
    "Num5",
    "Num6",
    "Num7",
    "Num8",
    "Num9",
    "Escape",
    "Tab",
    "Enter",
    "Ctrl+K",
    "Ctrl+C",
    "Ctrl+X",
    "Ctrl+V",
];

/// These keys already do something else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyInUse {
    /// The keys.
    pub keys: String,
    /// What they do.
    pub by: Option<&'static str>,
}

impl fmt::Display for KeyInUse {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.by {
            Some(title) => write!(out, "{} already does “{title}”", self.keys),
            None => write!(out, "{} always does the same and can't be used", self.keys),
        }
    }
}

impl std::error::Error for KeyInUse {}

fn is_reserved(keys: &str) -> bool {
    RESERVED.contains(&keys) || keys.strip_prefix("Alt+").is_some_and(|key| key.starts_with("Arrow"))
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
        commands().find(|command| self.keys(command).contains(&keys))
    }

    /// Lets a command have these keys and no others.
    pub fn set_keys(&mut self, command: &Command, keys: Vec<String>) -> Result<(), KeyInUse> {
        for key in &keys {
            let other = self.command(key).filter(|other| other.id != command.id);
            if other.is_some() || is_reserved(key) {
                return Err(KeyInUse { keys: key.clone(), by: other.map(|other| other.title) });
            }
        }
        if keys == command.keys {
            self.keys.remove(command.id);
        } else {
            self.keys.insert(command.id.to_owned(), keys);
        }
        Ok(())
    }

    /// Gives a command its usual keys. Commands that took them lose them.
    pub fn reset_keys(&mut self, command: &Command) {
        self.keys.remove(command.id);
        for (id, keys) in &mut self.keys {
            if id != command.id {
                keys.retain(|key| !command.keys.contains(&&**key));
            }
        }
    }

    /// Of commands that share a key, those with own keys go back to their usual ones.
    pub(super) fn repair_keys(&mut self) {
        let own: Vec<Command> = commands().filter(|command| self.keys.contains_key(command.id)).collect();
        self.keys.retain(|id, _| own.iter().any(|command| command.id == id));
        for command in own {
            let is_wrong = |key: &str| {
                is_reserved(key) || commands().any(|other| other.id != command.id && self.keys(&other).contains(&key))
            };
            if self.keys(&command).into_iter().any(is_wrong) {
                self.keys.remove(command.id);
            }
        }
    }
}
