use tools::{Axes, Kinds, Selection};

use super::{Action, Command, Done, Group};
use crate::{Adding, Editor, Problem, Viewing};

pub(super) const COMMANDS: &[Command] = &[
    Command {
        id: "undo",
        title: "Undo",
        formerly: &[],
        group: Group::Edit,
        keys: &["Ctrl+Z"],
        ready: |editor| editor.part().is_some_and(|part| part.history.can_undo() && part.drag.is_none()),
        action: Action::Do(|editor, _| travel(editor, true)),
        on: None,
    },
    Command {
        id: "redo",
        title: "Redo",
        formerly: &[],
        group: Group::Edit,
        keys: &["Ctrl+Y", "Ctrl+Shift+Z"],
        ready: |editor| editor.part().is_some_and(|part| part.history.can_redo() && part.drag.is_none()),
        action: Action::Do(|editor, _| travel(editor, false)),
        on: None,
    },
    Command {
        id: "delete",
        title: "Delete",
        formerly: &["Delete Selection"],
        group: Group::Edit,
        keys: &["Delete"],
        ready: |editor| editor.part().is_some_and(|part| !part.selection().is_empty()),
        action: Action::Do(|editor, viewing| editor.delete(viewing).map(|()| Done::default())),
        on: None,
    },
    Command {
        id: "cancel",
        title: "Cancel",
        formerly: &[],
        group: Group::Edit,
        keys: &["Escape"],
        ready: |_| true,
        action: Action::Do(cancel),
        on: None,
    },
];

fn travel(editor: &mut Editor, back: bool) -> Result<Done, Problem> {
    let went = editor.part_mut()?.travel(|history| if back { history.undo() } else { history.redo() });
    let nothing = if back { "Nothing to undo" } else { "Nothing to redo" };
    Ok(if went { Done::default() } else { Done::said(nothing) })
}

/// Ends what is going on, and first what was begun last. Limits that could be forgotten are gone then too.
fn cancel(editor: &mut Editor, viewing: &mut Viewing) -> Result<Done, Problem> {
    viewing.kinds = Kinds::ALL;
    (viewing.handling.axes, viewing.handling.touched) = (Axes::NONE, None);
    viewing.snap.length = None;
    let was_moving = editor.put_back() | viewing.handling.instant.take().is_some();
    if let Some(adding) = viewing.adding.take() {
        viewing.adding = adding.has_begun().then(|| Adding::new(adding.what));
    } else if !was_moving && editor.part().is_some() {
        editor.select(Selection::default())?;
    }
    Ok(Done::default())
}
