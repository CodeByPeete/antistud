use tools::{Axes, Kinds, Selection};

use super::Action::{Do, Edit};
use super::{Command, Done, Group, always, has_selection};
use crate::history::History;
use crate::{Adding, Editor, Problem, Viewing};

table! {
    Edit;
    "undo" "Undo" [] ["Ctrl+Z"] |editor| can_travel(editor, History::can_undo), Do(|editor, _| travel(editor, true));
    "redo" "Redo" [] ["Ctrl+Y", "Ctrl+Shift+Z"] |editor| can_travel(editor, History::can_redo),
        Do(|editor, _| travel(editor, false));
    "delete" "Delete" ["Delete Selection"] ["Delete"] has_selection, Edit(|editor, viewing| editor.delete(viewing));
    "cancel" "Cancel" [] ["Escape"] always, Edit(cancel);
}

/// Whether there is a step to go to, while nothing is held.
fn can_travel(editor: &Editor, can: fn(&History) -> bool) -> bool {
    editor.part().is_some_and(|part| can(&part.history) && part.drag.is_none())
}

fn travel(editor: &mut Editor, back: bool) -> Result<Done, Problem> {
    let went = editor.part_mut()?.travel(|history| if back { history.undo() } else { history.redo() });
    let nothing = if back { "Nothing to undo" } else { "Nothing to redo" };
    Ok(if went { Done::default() } else { Done::said(nothing) })
}

/// Ends what is going on, and first what was begun last. Limits that could be forgotten are gone then too.
fn cancel(editor: &mut Editor, viewing: &mut Viewing) -> Result<(), Problem> {
    viewing.kinds = Kinds::ALL;
    (viewing.handling.axes, viewing.handling.touched) = (Axes::NONE, None);
    viewing.snap.length = None;
    let was_moving = editor.put_back() | viewing.handling.instant.take().is_some();
    if let Some(adding) = viewing.adding.take() {
        viewing.adding = adding.has_begun().then(|| Adding::new(adding.what));
    } else if !was_moving && editor.part().is_some() {
        editor.select(Selection::default())?;
    }
    Ok(())
}
