use std::collections::BTreeSet;

use ldraw::Drawn;
use tools::Selection;

use super::{Action, Command, Done, Group};
use crate::{Editor, Problem, Viewing};

pub(super) const COMMANDS: &[Command] = &[
    Command {
        id: "select-all",
        title: "Select everything",
        formerly: &["Select All"],
        group: Group::Select,
        keys: &["Ctrl+A"],
        ready: |editor| editor.part().is_some(),
        action: Action::Do(select_all),
    },
    Command {
        id: "select-nothing",
        title: "Select nothing",
        formerly: &["Deselect All"],
        group: Group::Select,
        keys: &["Escape"],
        ready: |editor| editor.part().is_some_and(|part| !part.selection().is_empty()),
        action: Action::Do(|editor, _| editor.select(Selection::default()).map(|()| Done::default())),
    },
];

fn select_all(editor: &mut Editor, _: &mut Viewing) -> Result<Done, Problem> {
    let part = editor.part().ok_or(Problem::NoPart)?;
    let drawn = part.document().lines().filter(|line| Drawn::of(line.meaning()).is_some());
    let lines: BTreeSet<_> = drawn.map(|line| line.id()).collect();
    editor.select(Selection { lines, ..Selection::default() })?;
    Ok(Done::default())
}
