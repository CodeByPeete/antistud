use tools::{Kind, Selection, Settings, settings};

use super::{Action, Command, Done, Form, Group};
use crate::{Adding, Addition, Editor, Problem, Viewing};

/// A command that starts to add something by pressing points.
macro_rules! add {
    ($id:literal, $title:literal, [$($formerly:literal),*], $key:literal, $what:ident) => {
        Command {
            id: $id,
            title: $title,
            formerly: &[$($formerly),*],
            group: Group::Add,
            keys: &[$key],
            ready: |editor| editor.part().is_some(),
            action: Action::Do(|editor, viewing| start(editor, viewing, Addition::$what)),
        }
    };
}

/// A command that changes whether something about new shapes is so.
macro_rules! rule {
    ($id:literal, $title:literal, [$($formerly:literal),*], |$viewing:ident| $place:expr) => {
        Command {
            id: $id,
            title: $title,
            formerly: &[$($formerly),*],
            group: Group::Add,
            keys: &[],
            ready: |_| true,
            action: Action::Do(|_, $viewing| {
                let is_on: &mut bool = $place;
                *is_on = !*is_on;
                Ok(Done::default())
            }),
        }
    };
}

pub(super) const COMMANDS: &[Command] = &[
    add!("add-point", "Add points", ["Add a new vertex…"], "5", Point),
    add!("add-triangle", "Add triangles", ["Create a new triangle…"], "6", Triangle),
    add!("add-quad", "Add quads", ["Create a new quad…"], "7", Quad),
    add!("add-line", "Add lines", ["Create a new line…"], "8", Line),
    add!("add-conditional", "Add conditional lines", ["Create a new conditional line…"], "9", Conditional),
    add!("add-distance", "Measure distances", ["Create a new distance meter…"], "D", Distance),
    add!("add-angle", "Measure angles", ["Create a new angle protractor…"], "P", Angle),
    Command {
        id: "add-subpart",
        title: "Add a subpart",
        formerly: &["Create a Subpart"],
        group: Group::Add,
        keys: &[],
        ready: |editor| editor.part().is_some(),
        action: Action::Ask(Form {
            fields: Subpart::FIELDS,
            usual: |_, _| Subpart::default().write(),
            run: |editor, viewing, setup| {
                let Subpart { file } = Subpart::read(setup)?;
                if file.is_empty() { Ok(Done::default()) } else { start(editor, viewing, Addition::Subpart(file)) }
            },
        }),
    },
    rule!("turn-new-surfaces", "New surfaces show their back", ["Toggle BFC Winding (for new surfaces)"], |viewing| {
        &mut viewing.rules.turns_away
    }),
    rule!(
        "allow-invalid",
        "New surfaces may be bent or flat as a line",
        ["Allow the creation of invalid triangles and quads (3D Editor)"],
        |viewing| &mut viewing.rules.allows_invalid
    ),
    rule!(
        "cancel-with-right-button",
        "The right button drops the points of a new shape",
        ["The opposite mouse click cancels the action to add a line/triangle/quad"],
        |viewing| &mut viewing.mouse.cancels_adding
    ),
];

settings! {
    /// Which file to add.
    pub struct Subpart {
        /// Its name in a line of type 1.
        file: String = String::new(), "File", Kind::Text, "";
    }
}

/// Whether what a command switches or chooses is so, or nothing for other commands.
pub(super) fn is_on(id: &str, viewing: &Viewing) -> Option<bool> {
    let adds = |what: Addition| Some(viewing.adding.as_ref().is_some_and(|adding| adding.what == what));
    match id {
        "add-point" => adds(Addition::Point),
        "add-triangle" => adds(Addition::Triangle),
        "add-quad" => adds(Addition::Quad),
        "add-line" => adds(Addition::Line),
        "add-conditional" => adds(Addition::Conditional),
        "add-distance" => adds(Addition::Distance),
        "add-angle" => adds(Addition::Angle),
        "turn-new-surfaces" => Some(viewing.rules.turns_away),
        "allow-invalid" => Some(viewing.rules.allows_invalid),
        "cancel-with-right-button" => Some(viewing.mouse.cancels_adding),
        _ => None,
    }
}

/// Starts to add something. The same command again drops the points that were pressed, or ends it if there are none.
fn start(editor: &mut Editor, viewing: &mut Viewing, what: Addition) -> Result<Done, Problem> {
    editor.release();
    editor.select(Selection::default())?;
    viewing.handling.instant = None;
    let ends = viewing.adding.as_ref().is_some_and(|adding| adding.what == what && !adding.has_begun());
    viewing.adding = (!ends).then(|| Adding::new(what));
    Ok(Done::default())
}
