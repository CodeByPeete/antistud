use super::Action::{Do, Edit};
use super::{Command, Done, Group, Request, has_part, has_selection};
use crate::{Editor, Problem, Viewing};

table! {
    Edit;
    "copy" "Copy" [] ["Ctrl+C"] has_part, Do(copy);
    "cut" "Cut" [] ["Ctrl+X"] has_selection, Do(|editor, viewing| {
        let done = copy(editor, viewing)?;
        editor.delete(viewing)?;
        Ok(done)
    });
    "paste" "Paste" [] ["Ctrl+V"] |editor| editor.part().is_some() && !editor.clip().is_empty(),
        Edit(|editor, viewing| editor.paste(&editor.clip().clone(), viewing));
}

/// Copies what is selected, here and for other programs.
fn copy(editor: &mut Editor, viewing: &mut Viewing) -> Result<Done, Problem> {
    let text = editor.copy(viewing)?;
    Ok(text.map_or_else(Done::default, |text| Done::asked(Request::Copy(text))))
}
