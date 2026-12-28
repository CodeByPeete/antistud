use std::cmp::Reverse;

use decimal::Decimal;
use ldraw::{Colour, Drawn, Point, flatten, flatten_lines};
use mesh::VertexKey;
use tools::{Growth, Kind, Kinds, Reach, Selecting, Selection, Settings, Unit, settings};

use super::view::{switches, view};
use super::{Action, Command, Done, Form, Group, always, has_part, has_selection};
use crate::picking::is_file;
use crate::{Aim, Editor, Problem, Viewing};

/// A command that does something with the selection.
const fn command(
    ready: fn(&Editor) -> bool,
    id: &'static str,
    title: &'static str,
    formerly: &'static [&'static str],
    keys: &'static [&'static str],
    action: Action,
) -> Command {
    Command { id, title, formerly, group: Group::Select, keys, ready, action }
}

/// Selects what `$find` finds with a [`Selecting`] and a [`Viewing`].
macro_rules! find {
    (|$selecting:pat_param, $viewing:pat_param| $find:expr) => {
        Action::Do(|editor, $viewing| {
            let $selecting = editor.selecting()?;
            let selection = $find;
            editor.select_as_step(selection).map(|()| Done::default())
        })
    };
}

/// Spreads the selection, with the stored options or others.
macro_rules! grow {
    ($reach:expr, |$growth:ident| $usual:expr) => {
        Action::With(Form {
            fields: Growth::FIELDS,
            usual: |_, viewing| {
                let $growth = viewing.growth;
                $usual.write()
            },
            run: |editor, viewing, setup| {
                let selection = editor.selecting()?.grown($reach, viewing.kinds, &Growth::read(setup)?);
                editor.select_as_step(selection).map(|()| Done::default())
            },
        })
    };
}

/// Changes what the pointer looks for, or which kinds it can take.
macro_rules! choose {
    (|$viewing:ident| $change:expr) => {
        Action::Do(|_, $viewing| {
            $change;
            Ok(Done::default())
        })
    };
}

/// Changes what is hidden.
macro_rules! conceal {
    ($change:expr) => {
        Action::Do(|editor, _| $change(editor).map(|()| Done::default()))
    };
}

pub(super) const COMMANDS: &[Command] = &[
    command(
        has_part,
        "select-all",
        "Select everything",
        &["Select All"],
        &["Ctrl+A"],
        find!(|selecting, viewing| selecting.all(viewing.kinds, true)),
    ),
    command(
        has_part,
        "select-shown",
        "Select everything that is shown",
        &["All Shown"],
        &[],
        find!(|selecting, viewing| selecting.all(viewing.kinds, false)),
    ),
    command(
        has_selection,
        "select-nothing",
        "Select nothing",
        &["Deselect All", "None"],
        &["Ctrl+Shift+A"],
        Action::Do(|editor, _| editor.select_as_step(Selection::default()).map(|()| Done::default())),
    ),
    command(
        has_part,
        "select-inverse",
        "Select everything else",
        &["Inverse (Shown)"],
        &[],
        find!(|selecting, viewing| selecting.inverse(viewing.kinds)),
    ),
    command(
        has_selection,
        "select-touching",
        "Select what touches",
        &["Touching"],
        &["Alt+T"],
        grow!(Reach::Touching, |growth| growth),
    ),
    command(
        has_selection,
        "select-connected",
        "Select what is connected",
        &["Connected"],
        &["Alt+C"],
        grow!(Reach::Connected, |growth| growth),
    ),
    command(
        has_part,
        "select-alike",
        "Select everything that fits the options",
        &["Everything"],
        &[],
        grow!(Reach::Alike, |growth| growth),
    ),
    command(
        has_selection,
        "select-same-kind",
        "Select the same kind",
        &["Everything", "with Same Type"],
        &[],
        grow!(Reach::Alike, |growth| Growth { same_kind: true, ..growth }),
    ),
    command(
        has_selection,
        "select-same-plane",
        "Select the same plane",
        &[],
        &[],
        find!(|selecting, viewing| selecting.same_plane(viewing.kinds)),
    ),
    command(
        has_selection,
        "select-same-colour",
        "Select the same colour",
        &["All Shown with Same Colours"],
        &[],
        find!(|selecting, viewing| selecting.same_colours(viewing.kinds, false)),
    ),
    command(
        has_selection,
        "select-same-colour-hidden",
        "Select the same colour, also what is hidden",
        &["All with Same Colours"],
        &["Ctrl+Alt+C"],
        find!(|selecting, viewing| selecting.same_colours(viewing.kinds, true)),
    ),
    command(
        has_part,
        "select-isolated",
        "Select points that nothing uses",
        &["Isolated Vertices"],
        &[],
        find!(|selecting, _| selecting.isolated()),
    ),
    command(
        always,
        "select-options",
        "Options for selecting what touches, is connected or alike",
        &["with Same Orientation", "with Specified Accuracy", "with Edge Adjacency", "Stop Selection at Edges"],
        &[],
        Action::Ask(Form {
            fields: Growth::FIELDS,
            usual: |_, viewing| viewing.growth.write(),
            run: |_, viewing, setup| {
                viewing.growth = Growth::read(setup)?;
                Ok(Done::default())
            },
        }),
    ),
    command(
        has_part,
        "select-point",
        "Select a point by its coordinates",
        &["Select Single Vertex"],
        &[],
        Action::Ask(Form {
            fields: Coordinates::FIELDS,
            usual: |_, _| Coordinates::default().write(),
            run: |editor, _, setup| select_point(editor, &Coordinates::read(setup)?),
        }),
    ),
    command(
        has_part,
        "select-next",
        "Select the next line",
        &["Next Item"],
        &[],
        Action::Do(|editor, _| select_beside(editor, true)),
    ),
    command(
        has_part,
        "select-previous",
        "Select the previous line",
        &["Previous Item"],
        &[],
        Action::Do(|editor, _| select_beside(editor, false)),
    ),
    command(
        has_selection,
        "deselect-kind",
        "Deselect what the pointer looks for",
        &[],
        &[],
        Action::With(Form {
            fields: Dropping::FIELDS,
            usual: |_, _| Dropping::default().write(),
            run: |editor, viewing, setup| deselect(editor, viewing.aim, &Dropping::read(setup)?),
        }),
    ),
    command(
        has_selection,
        "take-colour",
        "Take the colour of the selection for new shapes",
        &["Take Colour from Selection"],
        &[],
        Action::Do(|editor, viewing| {
            viewing.rules.colour = editor.selected_colour().unwrap_or(viewing.rules.colour);
            Ok(Done::default())
        }),
    ),
    command(
        always,
        "aim-points",
        "Select points",
        &["Vertices"],
        &["F2"],
        choose!(|viewing| viewing.aim = Aim::Points),
    ),
    command(always, "aim-faces", "Select faces", &["Surfaces"], &["F3"], choose!(|viewing| viewing.aim = Aim::Faces)),
    command(always, "aim-edges", "Select lines", &["Lines"], &["F4"], choose!(|viewing| viewing.aim = Aim::Edges)),
    command(
        always,
        "aim-subparts",
        "Select subparts",
        &["Subfiles"],
        &["F5"],
        choose!(|viewing| viewing.aim = Aim::Subparts),
    ),
    command(
        always,
        "select-any-kind",
        "Any kind can be selected",
        &["All Types"],
        &[],
        choose!(|viewing| viewing.kinds = Kinds::ALL),
    ),
    command(
        always,
        "select-no-kind",
        "No kind can be selected",
        &["Nothing"],
        &[],
        choose!(|viewing| viewing.kinds = Kinds::NONE),
    ),
    command(has_selection, "hide", "Hide", &["Hide Selection"], &["Alt+H"], conceal!(Editor::hide)),
    command(has_selection, "show-selected", "Show again", &["Show"], &["Alt+Shift+H"], conceal!(Editor::show_selected)),
    command(has_hidden, "show-all", "Show everything", &["Show All"], &[], conceal!(Editor::show_all)),
    command(has_selection, "show-only", "Show only this", &["Draw Selection"], &[], conceal!(Editor::show_only)),
    command(
        has_selection,
        "show-until",
        "Show only up to this line",
        &["Draw Until Selection"],
        &[],
        conceal!(Editor::show_until),
    ),
];

switches! {
    Group::Select;
    ("select-kind-points", "Points can be selected", ["Vertices"], [], |viewing| viewing.kinds.points),
    ("select-kind-lines", "Lines can be selected", ["Lines"], [], |viewing| viewing.kinds.lines),
    ("select-kind-triangles", "Triangles can be selected", ["Triangles"], [], |viewing| viewing.kinds.triangles),
    ("select-kind-quads", "Quads can be selected", ["Quads"], [], |viewing| viewing.kinds.quads),
    ("select-kind-conditionals", "Conditional lines can be selected", ["Conditional Lines"], [], |viewing| viewing.kinds.conditionals),
    ("select-only-colour", "Only touching or connected things in the same colour", ["with Same Colour"], ["Alt+S"], |viewing| viewing.growth.same_colour),
    ("select-through", "Select through transparent surfaces", ["Toggle Selection through transparent Subfiles/Objects"], [], |viewing| viewing.sees_through),
}

/// Whether the pointer looks for what a command chooses, or nothing for other commands.
pub(super) fn is_aim(id: &str, viewing: &Viewing) -> Option<bool> {
    let aim = match id {
        "aim-points" => Aim::Points,
        "aim-faces" => Aim::Faces,
        "aim-edges" => Aim::Edges,
        "aim-subparts" => Aim::Subparts,
        _ => return None,
    };
    Some(viewing.aim == aim)
}

fn has_hidden(editor: &Editor) -> bool {
    editor.part().is_some_and(|part| !part.hidden().is_empty())
}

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

settings! {
    /// What is kept when one kind is deselected.
    pub struct Dropping {
        /// Whether subparts stay selected.
        keeps_subparts: bool = false, "Keep subparts", Kind::Switch, "Subparts stay selected with all their shapes.";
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
    editor.select_as_step(selection)?;
    Ok(Done::default())
}

/// Selects the shown line after the last selected one, or before the first one. The first line follows the last one.
fn select_beside(editor: &mut Editor, forward: bool) -> Result<Done, Problem> {
    let part = editor.part().ok_or(Problem::NoPart)?;
    let (document, hidden, selection) = (part.document(), part.hidden(), part.selection());
    let selected = selection.lines.iter().chain(selection.inside.iter().map(|(line, _)| line));
    let selected = selected.filter_map(|line| document.position(*line));
    let from = if forward { selected.max() } else { selected.min() };
    let shown = document
        .lines()
        .enumerate()
        .filter(|(_, line)| Drawn::of(line.meaning()).is_some() && !hidden.lines.contains(&line.id()));
    let shown = shown.map(|(at, line)| (at, line.id()));
    let next = if forward {
        shown.min_by_key(|(at, _)| (from.is_some_and(|from| *at <= from), *at))
    } else {
        shown.min_by_key(|(at, _)| (from.is_some_and(|from| *at >= from), Reverse(*at)))
    };
    let lines = next.map(|(_, line)| line).into_iter().collect();
    editor.select_as_step(Selection { lines, ..Selection::default() })?;
    Ok(Done::default())
}

/// Lets go of the kind that the pointer looks for.
fn deselect(editor: &mut Editor, aim: Aim, Dropping { keeps_subparts }: &Dropping) -> Result<Done, Problem> {
    let kinds = match aim {
        Aim::Points => Kinds { points: true, ..Kinds::NONE },
        Aim::Edges => Kinds { lines: true, conditionals: true, ..Kinds::NONE },
        Aim::Faces => Kinds { triangles: true, quads: true, ..Kinds::NONE },
        Aim::Subparts => Kinds::NONE,
    };
    let selection = if aim == Aim::Subparts && !keeps_subparts {
        let part = editor.part().ok_or(Problem::NoPart)?;
        let mut selection = part.selection().clone();
        selection.lines.retain(|line| !is_file(part, line));
        selection
    } else {
        editor.selecting()?.without(kinds, *keeps_subparts)
    };
    editor.select_as_step(selection)?;
    Ok(Done::default())
}

impl Editor {
    /// Looks for something that belongs to the selection.
    pub(crate) fn selecting(&self) -> Result<Selecting<'_>, Problem> {
        let part = self.part().ok_or(Problem::NoPart)?;
        Ok(Selecting::new(part.document(), part.file(), self.library(), part.selection(), part.hidden()))
    }

    /// The colour of the first selected line or shape, in the order of the text.
    fn selected_colour(&self) -> Option<Colour> {
        let part = self.part()?;
        let (document, selection) = (part.document(), part.selection());
        let lines = selection.lines.iter().chain(selection.inside.iter().map(|(line, _)| line));
        let first = *lines.min_by_key(|line| document.position(**line))?;
        if let Some(place) = selection.inside.range((first, 0)..).find(|(line, _)| *line == first) {
            let shapes = flatten_lines(document, part.file(), self.library(), &|line| line == first).shapes;
            return shapes.iter().find(|placed| placed.inside == Some(place.1)).map(|placed| placed.shape.colour);
        }
        match Drawn::of(document.line(first)?.meaning())? {
            Drawn::Shape(shape) => Some(shape.colour),
            Drawn::Reference(reference) => Some(reference.colour),
        }
    }
}
