use super::Action::Do;
use super::{Command, Done, Group, Request, always};
use crate::{Part, Problem};

table! {
    File;
    "open" "Open" ["Open DAT File"] ["Ctrl+O"] always, Do(|_, _| Ok(Done::asked(Request::Open)));
    "save" "Save" [] ["Ctrl+S"] |editor| editor.part().is_some_and(Part::is_changed),
        Do(|editor, _| Ok(Done::asked(Request::Save(editor.part().ok_or(Problem::NoPart)?.id()))));
}
