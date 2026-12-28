use std::fmt;

use super::Settings;
use crate::{Command, Editor, Group, commands};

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

/// Whether these keys always do the same: they move what is selected, type a colour number or leave a place. While
/// somebody writes in the text, only what is written and the cursor need their keys.
fn is_reserved(group: Group, keys: &str) -> bool {
    let everywhere = ["Ctrl+C", "Ctrl+X", "Ctrl+V", "Ctrl+K"].contains(&keys);
    if group == Group::Text {
        let plain = keys.strip_prefix("Shift+").unwrap_or(keys);
        return everywhere || plain.chars().count() == 1 || plain.starts_with("Arrow") || is_for_writing(plain);
    }
    everywhere
        || keys.strip_prefix("Alt+").unwrap_or(keys).starts_with("Arrow")
        || keys.strip_prefix("Num").is_some_and(|key| matches!(key.as_bytes(), [b'0'..=b'9']))
        || ["Escape", "Tab", "Enter"].contains(&keys)
}

fn is_for_writing(keys: &str) -> bool {
    ["Tab", "Enter", "Space", " ", "Backspace", "Delete", "Home", "End", "PageUp", "PageDown"].contains(&keys)
}

/// Whether two commands would hear the same keys. In the text and while something is moved, those of the commands for
/// that count first.
fn compete(one: &Command, other: &Command) -> bool {
    let is_alone = |command: &Command| matches!(command.group, Group::Text | Group::Moving);
    one.id != other.id && (one.group == other.group || !is_alone(one) && !is_alone(other))
}

impl Settings {
    /// The keys for a command.
    pub fn keys(&self, command: &Command) -> Vec<&str> {
        match self.keys.get(command.id) {
            Some(own) => own.iter().map(String::as_str).collect(),
            None => command.keys.to_vec(),
        }
    }

    /// The first keys of a command as people read them, for example `Ctrl Shift S`.
    pub fn first_keys(&self, command: &Command) -> Option<String> {
        Some(self.keys(command).first()?.replace('+', " "))
    }

    /// Which command these keys stand for outside of the text.
    pub fn command(&self, keys: &str, editor: &Editor) -> Option<Command> {
        let moving = self.commands(keys).find(|command| command.group == Group::Moving);
        let usual = || self.commands(keys).find(|command| !matches!(command.group, Group::Text | Group::Moving));
        moving.filter(|_| editor.is_dragging()).or_else(usual)
    }

    /// Which command for the text these keys stand for.
    pub fn text_command(&self, keys: &str) -> Option<Command> {
        self.commands(keys).find(|command| command.group == Group::Text)
    }

    fn commands(&self, keys: &str) -> impl Iterator<Item = Command> {
        commands().filter(move |command| self.keys(command).contains(&keys))
    }

    /// Lets a command have these keys and no others.
    pub fn set_keys(&mut self, command: &Command, keys: Vec<String>) -> Result<(), KeyInUse> {
        for key in &keys {
            let other = self.commands(key).find(|other| compete(command, other));
            if other.is_some() || is_reserved(command.group, key) {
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
                is_reserved(command.group, key) || self.commands(key).any(|other| compete(&command, &other))
            };
            if self.keys(&command).into_iter().any(is_wrong) {
                self.keys.remove(command.id);
            }
        }
    }
}
