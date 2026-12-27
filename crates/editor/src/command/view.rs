use super::{Action, Command, Done, Group};

pub(super) const COMMANDS: &[Command] = &[
    Command {
        id: "left-side",
        title: "Left side",
        formerly: &[],
        group: Group::View,
        keys: &[],
        ready: |_| true,
        action: Action::Do(|_, viewing| {
            viewing.places.left = !viewing.places.left;
            Ok(Done::default())
        }),
    },
    Command {
        id: "right-side",
        title: "Right side",
        formerly: &[],
        group: Group::View,
        keys: &[],
        ready: |_| true,
        action: Action::Do(|_, viewing| {
            viewing.places.right = !viewing.places.right;
            Ok(Done::default())
        }),
    },
    Command {
        id: "text",
        title: "Text",
        formerly: &[],
        group: Group::View,
        keys: &[],
        ready: |_| true,
        action: Action::Do(|_, viewing| {
            viewing.places.text = !viewing.places.text;
            Ok(Done::default())
        }),
    },
];
