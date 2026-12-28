use super::{Action, Command, Done, Group, Request};
use crate::pictures::facing;
use crate::{Editor, Problem};

macro_rules! picture {
    ($id:literal, $title:literal, [$($formerly:literal),*], $action:expr) => {
        picture!($id, $title, [$($formerly),*], $action, Done::default())
    };
    ($id:literal, $title:literal, [$($formerly:literal),*], $action:expr, $done:expr) => {
        Command {
            id: $id,
            title: $title,
            formerly: &["Background Image", $($formerly),*],
            group: Group::View,
            keys: &[],
            ready: |editor| editor.part().is_some(),
            action: Action::Do(|editor, viewing| {
                let action: fn(&mut Editor, &mut crate::Viewing) -> Result<(), Problem> = $action;
                action(editor, viewing).map(|()| $done)
            }),
            on: None,
        }
    };
}

pub(super) const COMMANDS: &[Command] = &[
    picture!("next-picture", "Background picture", ["Next"], |editor, _| editor.turn_to_picture(true)),
    picture!("previous-picture", "Previous background picture", ["Previous"], |editor, _| {
        editor.turn_to_picture(false)
    }),
    picture!("choose-picture", "Choose the file of the background picture", ["Browse"], |_, _| Ok(()), {
        Done::asked(Request::ChoosePicture)
    }),
    picture!("face-picture", "Look straight at the background picture", ["Focus"], |editor, viewing| {
        if editor.picture().is_none() {
            editor.turn_to_picture(true)?;
        }
        if let Some((_, picture)) = editor.picture() {
            viewing.look(viewing.active, facing(picture, viewing.eye().camera));
        }
        Ok(())
    }),
    picture!("measure-picture", "Set the size of the background picture", ["Calibrate"], |editor, viewing| {
        if editor.picture().is_none() {
            editor.turn_to_picture(true)?;
        }
        if let Some((id, _)) = editor.picture() {
            viewing.begin_measuring(id);
        }
        Ok(())
    }),
];
