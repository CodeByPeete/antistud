use super::Action::{Do, Edit};
use super::{Command, Done, Group, Request, has_part};
use crate::pictures::facing;

table! {
    View;
    "next-picture" "Background picture" ["Background Image", "Next"] [] has_part,
        Edit(|editor, _| editor.turn_to_picture(true));
    "previous-picture" "Previous background picture" ["Background Image", "Previous"] [] has_part,
        Edit(|editor, _| editor.turn_to_picture(false));
    "choose-picture" "Choose the file of the background picture" ["Background Image", "Browse"] [] has_part,
        Do(|_, _| Ok(Done::asked(Request::ChoosePicture)));
    "face-picture" "Look straight at the background picture" ["Background Image", "Focus"] [] has_part,
        Edit(|editor, viewing| {
            let (_, picture) = editor.some_picture()?;
            viewing.look(viewing.active, facing(picture, viewing.eye().camera));
            Ok(())
        });
    "measure-picture" "Set the size of the background picture" ["Background Image", "Calibrate"] [] has_part,
        Edit(|editor, viewing| {
            let (id, _) = editor.some_picture()?;
            viewing.begin_measuring(id);
            Ok(())
        });
}
