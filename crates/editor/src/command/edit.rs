use ldraw::Change;
use tools::{Select, Selection};

use super::{Action, Command, Done, Group};
use crate::{Editor, Problem, Step, Viewing};

pub(super) const COMMANDS: &[Command] = &[
    Command {
        id: "undo",
        title: "Undo",
        formerly: &[],
        group: Group::Edit,
        keys: &["Ctrl+Z"],
        ready: |editor| editor.part().is_some_and(|part| part.history.can_undo()),
        action: Action::Do(|editor, _| travel(editor, true)),
    },
    Command {
        id: "redo",
        title: "Redo",
        formerly: &[],
        group: Group::Edit,
        keys: &["Ctrl+Y", "Ctrl+Shift+Z"],
        ready: |editor| editor.part().is_some_and(|part| part.history.can_redo()),
        action: Action::Do(|editor, _| travel(editor, false)),
    },
    Command {
        id: "delete",
        title: "Delete",
        formerly: &["Delete Selection"],
        group: Group::Edit,
        keys: &["Delete"],
        ready: |editor| editor.part().is_some_and(|part| !part.selection().lines.is_empty()),
        action: Action::Do(delete),
    },
];

fn travel(editor: &mut Editor, back: bool) -> Result<Done, Problem> {
    let went = editor.part_mut()?.travel(|history| if back { history.undo() } else { history.redo() });
    let nothing = if back { "Nothing to undo" } else { "Nothing to redo" };
    Ok(if went { Done::default() } else { Done::said(nothing) })
}

fn delete(editor: &mut Editor, _: &mut Viewing) -> Result<Done, Problem> {
    let part = editor.part().ok_or(Problem::NoPart)?;
    let lines = &part.selection().lines;
    if lines.is_empty() {
        return Err(Problem::NothingSelected);
    }
    let edit = lines.iter().map(|id| Change::Remove(*id)).collect();
    editor.edit(&edit, Select::These(Selection::default()), Step::New)?;
    Ok(Done::default())
}
