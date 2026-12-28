use super::{Action, Command, Done, Group, Request};
use crate::{Editor, Problem, Viewing};

pub(super) const COMMANDS: &[Command] = &[
    Command {
        id: "copy",
        title: "Copy",
        formerly: &[],
        group: Group::Edit,
        keys: &["Ctrl+C"],
        ready: |editor| editor.part().is_some(),
        action: Action::Do(copy),
        on: None,
    },
    Command {
        id: "cut",
        title: "Cut",
        formerly: &[],
        group: Group::Edit,
        keys: &["Ctrl+X"],
        ready: |editor| editor.part().is_some_and(|part| !part.selection().is_empty()),
        action: Action::Do(|editor, viewing| {
            let done = copy(editor, viewing)?;
            editor.delete(viewing)?;
            Ok(done)
        }),
        on: None,
    },
    Command {
        id: "paste",
        title: "Paste",
        formerly: &[],
        group: Group::Edit,
        keys: &["Ctrl+V"],
        ready: |editor| editor.part().is_some() && !editor.clip().is_empty(),
        action: Action::Do(|editor, viewing| editor.paste(&editor.clip().clone(), viewing).map(|()| Done::default())),
        on: None,
    },
];

/// Copies what is selected, here and for other programs.
fn copy(editor: &mut Editor, viewing: &mut Viewing) -> Result<Done, Problem> {
    let text = editor.copy(viewing)?;
    Ok(text.map_or_else(Done::default, |text| Done::asked(Request::Copy(text))))
}
