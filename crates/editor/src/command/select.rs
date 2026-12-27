use std::cmp::Reverse;

use decimal::Decimal;
use ldraw::{Colour, Drawn, Point, flatten, flatten_lines};
use mesh::VertexKey;
use tools::{Growth, Kind, Kinds, Reach, Selecting, Selection, Settings, Unit, settings};

use super::view::{switches, view};
use super::{Action, Command, Done, Form, Group, always, has_part, has_selection};
use crate::picking::is_file;
use crate::{Aim, Editor, Problem, Viewing};

/// Commands around the selection.
macro_rules! table {
    ($(($ready:expr, $id:literal, $title:literal, [$($formerly:literal),*], [$($key:literal),*], $action:expr),)*) => {
        pub(super) const COMMANDS: &[Command] = &[$(Command {
            id: $id,
            title: $title,
            formerly: &[$($formerly),*],
            group: Group::Select,
            keys: &[$($key),*],
            ready: $ready,
            action: $action,
        },)*];
    };
}

/// Changes something without asking.
macro_rules! does {
    (|$editor:pat_param, $viewing:pat_param| $change:expr) => {
        Action::Do(|$editor, $viewing| {
            $change;
            Ok(Done::default())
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
                let growth = Growth::read(setup)?;
                editor.select_as_step(editor.selecting()?.grown($reach, viewing.kinds, &growth))?;
                Ok(Done::default())
            },
        })
    };
}

table! {
    (has_part, "select-all", "Select everything", ["Select All"], ["Ctrl+A"],
        does!(|editor, viewing| editor.select_as_step(editor.selecting()?.all(viewing.kinds, true))?)),
    (has_part, "select-shown", "Select everything that is shown", ["All Shown"], [],
        does!(|editor, viewing| editor.select_as_step(editor.selecting()?.all(viewing.kinds, false))?)),
    (has_selection, "select-nothing", "Select nothing", ["Deselect All", "None"], ["Ctrl+Shift+A"],
        does!(|editor, _| editor.select_as_step(Selection::default())?)),
    (has_part, "select-inverse", "Select everything else", ["Inverse (Shown)"], [],
        does!(|editor, viewing| editor.select_as_step(editor.selecting()?.inverse(viewing.kinds))?)),
    (has_selection, "select-touching", "Select what touches", ["Touching"], ["Alt+T"],
        grow!(Reach::Touching, |growth| growth)),
    (has_selection, "select-connected", "Select what is connected", ["Connected"], ["Alt+C"],
        grow!(Reach::Connected, |growth| growth)),
    (has_part, "select-alike", "Select everything that fits the options", ["Everything"], [],
        grow!(Reach::Alike, |growth| growth)),
    (has_selection, "select-same-kind", "Select the same kind", ["Everything", "with Same Type"], [],
        grow!(Reach::Alike, |growth| Growth { same_kind: true, ..growth })),
    (has_selection, "select-same-plane", "Select the same plane", [], [],
        does!(|editor, viewing| editor.select_as_step(editor.selecting()?.same_plane(viewing.kinds))?)),
    (has_selection, "select-same-colour", "Select the same colour", ["All Shown with Same Colours"], [],
        does!(|editor, viewing| editor.select_as_step(editor.selecting()?.same_colours(viewing.kinds, false))?)),
    (has_selection, "select-same-colour-hidden", "Select the same colour, also what is hidden", ["All with Same Colours"], ["Ctrl+Alt+C"],
        does!(|editor, viewing| editor.select_as_step(editor.selecting()?.same_colours(viewing.kinds, true))?)),
    (has_part, "select-isolated", "Select points that nothing uses", ["Isolated Vertices"], [],
        does!(|editor, _| editor.select_as_step(editor.selecting()?.isolated())?)),
    (always, "select-options", "Options for selecting what touches, is connected or alike",
        ["with Same Orientation", "with Specified Accuracy", "with Edge Adjacency", "Stop Selection at Edges"], [],
        Action::Ask(Form {
            fields: Growth::FIELDS,
            usual: |_, viewing| viewing.growth.write(),
            run: |_, viewing, setup| {
                viewing.growth = Growth::read(setup)?;
                Ok(Done::default())
            },
        })),
    (has_part, "select-point", "Select a point by its coordinates", ["Select Single Vertex"], [],
        Action::Ask(Form {
            fields: Coordinates::FIELDS,
            usual: |_, _| Coordinates::default().write(),
            run: |editor, _, setup| select_point(editor, &Coordinates::read(setup)?),
        })),
    (has_part, "select-next", "Select the next line", ["Next Item"], [], does!(|editor, _| select_beside(editor, true)?)),
    (has_part, "select-previous", "Select the previous line", ["Previous Item"], [], does!(|editor, _| select_beside(editor, false)?)),
    (has_selection, "deselect-kind", "Deselect what the pointer looks for", [], [],
        Action::With(Form {
            fields: Dropping::FIELDS,
            usual: |_, _| Dropping::default().write(),
            run: |editor, viewing, setup| deselect(editor, viewing.aim, &Dropping::read(setup)?),
        })),
    (has_selection, "take-colour", "Take the colour of the selection for new shapes", ["Take Colour from Selection"], [],
        does!(|editor, viewing| viewing.rules.colour = editor.selected_colour().unwrap_or(viewing.rules.colour))),
    (always, "aim-points", "Select points", ["Vertices"], ["F2"], does!(|_, viewing| viewing.aim = Aim::Points)),
    (always, "aim-faces", "Select faces", ["Surfaces"], ["F3"], does!(|_, viewing| viewing.aim = Aim::Faces)),
    (always, "aim-edges", "Select lines", ["Lines"], ["F4"], does!(|_, viewing| viewing.aim = Aim::Edges)),
    (always, "aim-subparts", "Select subparts", ["Subfiles"], ["F5"], does!(|_, viewing| viewing.aim = Aim::Subparts)),
    (always, "select-any-kind", "Any kind can be selected", ["All Types"], [], does!(|_, viewing| viewing.kinds = Kinds::ALL)),
    (always, "select-no-kind", "No kind can be selected", ["Nothing"], [], does!(|_, viewing| viewing.kinds = Kinds::NONE)),
    (has_selection, "hide", "Hide", ["Hide Selection"], ["Alt+H"], does!(|editor, _| editor.hide()?)),
    (has_selection, "show-selected", "Show again", ["Show"], ["Alt+Shift+H"], does!(|editor, _| editor.show_selected()?)),
    (has_hidden, "show-all", "Show everything", ["Show All"], [], does!(|editor, _| editor.show_all()?)),
    (has_selection, "show-only", "Show only this", ["Draw Selection"], [], does!(|editor, _| editor.show_only()?)),
    (has_selection, "show-until", "Show only up to this line", ["Draw Until Selection"], [], does!(|editor, _| editor.show_until()?)),
}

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
fn select_beside(editor: &mut Editor, forward: bool) -> Result<(), Problem> {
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
    editor.select_as_step(Selection { lines, ..Selection::default() })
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
