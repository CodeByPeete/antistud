use std::collections::BTreeSet;

use decimal::Decimal;
use ldraw::{Drawn, Point, flatten};
use mesh::VertexKey;
use tools::{Kind, Selection, Settings, Unit, settings};

use super::{Action, Command, Done, Form, Group};
use crate::{Editor, Problem, Viewing};

pub(super) const COMMANDS: &[Command] = &[
    Command {
        id: "select-all",
        title: "Select everything",
        formerly: &["Select All"],
        group: Group::Select,
        keys: &["Ctrl+A"],
        ready: |editor| editor.part().is_some(),
        action: Action::Do(select_all),
    },
    Command {
        id: "select-nothing",
        title: "Select nothing",
        formerly: &["Deselect All"],
        group: Group::Select,
        keys: &["Ctrl+Shift+A"],
        ready: |editor| editor.part().is_some_and(|part| !part.selection().is_empty()),
        action: Action::Do(|editor, _| editor.select(Selection::default()).map(|()| Done::default())),
    },
    Command {
        id: "select-point",
        title: "Select a point by its coordinates",
        formerly: &["Select Single Vertex"],
        group: Group::Select,
        keys: &[],
        ready: |editor| editor.part().is_some(),
        action: Action::Ask(Form {
            fields: Coordinates::FIELDS,
            usual: |_, _| Coordinates::default().write(),
            run: |editor, _, setup| select_point(editor, &Coordinates::read(setup)?),
        }),
    },
];

const FAR: Decimal = Decimal::new(1_000_000, 0);
const COORDINATE: Kind = Kind::Number { least: Decimal::new(-1_000_000, 0), most: FAR, unit: Unit::Length };

settings! {
    /// Where a point is.
    pub struct Coordinates {
        /// To the right.
        x: Decimal = Decimal::ZERO, "X", COORDINATE, "";
        /// Down.
        y: Decimal = Decimal::ZERO, "Y", COORDINATE, "";
        /// Away.
        z: Decimal = Decimal::ZERO, "Z", COORDINATE, "";
    }
}

/// Adds the point that is there to what is selected.
fn select_point(editor: &mut Editor, at: &Coordinates) -> Result<Done, Problem> {
    let part = editor.part().ok_or(Problem::NoPart)?;
    let key = VertexKey::new(Point::new(at.x, at.y, at.z));
    let shapes = flatten(part.document(), part.file(), editor.library()).shapes;
    let mut points = shapes.iter().flat_map(|placed| placed.shape.points());
    let Some(point) = points.find(|point| VertexKey::new(**point) == key) else {
        return Ok(Done::said("There is no point"));
    };
    let mut selection = part.selection().clone();
    selection.points.insert(key, *point);
    editor.select(selection)?;
    Ok(Done::default())
}

fn select_all(editor: &mut Editor, _: &mut Viewing) -> Result<Done, Problem> {
    let part = editor.part().ok_or(Problem::NoPart)?;
    let drawn = part.document().lines().filter(|line| Drawn::of(line.meaning()).is_some());
    let lines: BTreeSet<_> = drawn.map(|line| line.id()).collect();
    editor.select(Selection { lines, ..Selection::default() })?;
    Ok(Done::default())
}
