use super::{Action, Command, Done, Group, Request};
use crate::{Part, Problem};

pub(super) const COMMANDS: &[Command] = &[
    Command {
        id: "open",
        title: "Open",
        formerly: &["Open DAT File"],
        group: Group::File,
        keys: &["Ctrl+O"],
        ready: |_| true,
        action: Action::Do(|_, _| Ok(Done::asked(Request::Open))),
        on: None,
    },
    Command {
        id: "save",
        title: "Save",
        formerly: &[],
        group: Group::File,
        keys: &["Ctrl+S"],
        ready: |editor| editor.part().is_some_and(Part::is_changed),
        action: Action::Do(|editor, _| Ok(Done::asked(Request::Save(editor.part().ok_or(Problem::NoPart)?.id())))),
        on: None,
    },
];
