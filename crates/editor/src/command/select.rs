use std::cmp::Reverse;

use decimal::Decimal;
use ldraw::{Colour, Drawn, LineId, Point, flatten};
use mesh::VertexKey;
use tools::{Growth, Kind, Kinds, Reach, Selecting, Selection, Settings, Unit, settings};

use super::Action::{Ask, Choose, Edit, Look, With};
use super::{Command, Done, Form, Group, always, has_part, has_selection};
use crate::picking::is_file;
use crate::{Aim, Editor, Problem, Viewing};

/// Spreads the selection, with the stored options or others.
macro_rules! grow {
    ($reach:ident) => {
        grow!($reach, |viewing| viewing.growth)
    };
    ($reach:ident, |$viewing:ident| $usual:expr) => {
        With(form!(Growth, |$viewing| $usual, |editor, viewing, growth| {
            editor.select_as_step(editor.selecting()?.grown(Reach::$reach, viewing.kinds, &growth))?;
            Ok(Done::default())
        }))
    };
}

table! {
    Select;
    "select-all" "Select everything" ["Select All"] ["Ctrl+A"] has_part,
        Edit(|editor, viewing| editor.select_as_step(editor.selecting()?.all(viewing.kinds, true)));
    "select-shown" "Select everything that is shown" ["All Shown"] [] has_part,
        Edit(|editor, viewing| editor.select_as_step(editor.selecting()?.all(viewing.kinds, false)));
    "select-nothing" "Select nothing" ["Deselect All", "None"] ["Ctrl+Shift+A"] has_selection,
        Edit(|editor, _| editor.select_as_step(Selection::default()));
    "select-inverse" "Select everything else" ["Inverse (Shown)"] [] has_part,
        Edit(|editor, viewing| editor.select_as_step(editor.selecting()?.inverse(viewing.kinds)));
    "select-touching" "Select what touches" ["Touching"] ["Alt+T"] has_selection, grow!(Touching);
    "select-connected" "Select what is connected" ["Connected"] ["Alt+C"] has_selection, grow!(Connected);
    "select-alike" "Select everything that fits the options" ["Everything"] [] has_part, grow!(Alike);
    "select-same-kind" "Select the same kind" ["Everything", "with Same Type"] [] has_selection,
        grow!(Alike, |viewing| Growth { same_kind: true, ..viewing.growth });
    "select-same-plane" "Select the same plane" [] [] has_selection,
        Edit(|editor, viewing| editor.select_as_step(editor.selecting()?.same_plane(viewing.kinds)));
    "select-same-colour" "Select the same colour" ["All Shown with Same Colours"] [] has_selection,
        Edit(|editor, viewing| editor.select_as_step(editor.selecting()?.same_colours(viewing.kinds, false)));
    "select-same-colour-hidden" "Select the same colour, also what is hidden" ["All with Same Colours"] ["Ctrl+Alt+C"]
        has_selection,
        Edit(|editor, viewing| editor.select_as_step(editor.selecting()?.same_colours(viewing.kinds, true)));
    "select-isolated" "Select points that nothing uses" ["Isolated Vertices"] [] has_part,
        Edit(|editor, _| editor.select_as_step(editor.selecting()?.isolated()));
    "select-options" "Options for selecting what touches, is connected or alike"
        ["with Same Orientation", "with Specified Accuracy", "with Edge Adjacency", "Stop Selection at Edges"] [] always,
        Ask(form!(Growth, |viewing| viewing.growth, |_, viewing, growth| {
            viewing.growth = growth;
            Ok(Done::default())
        }));
    "select-point" "Select a point by its coordinates" ["Select Single Vertex"] [] has_part,
        Ask(form!(Coordinates, |_| Coordinates::default(), |editor, _, at| select_point(editor, &at)));
    "select-next" "Select the next line" ["Next Item"] [] has_part, Edit(|editor, _| select_beside(editor, true));
    "select-previous" "Select the previous line" ["Previous Item"] [] has_part,
        Edit(|editor, _| select_beside(editor, false));
    "deselect-kind" "Deselect what the pointer looks for" [] [] has_selection,
        With(form!(Dropping, |_| Dropping::default(), |editor, viewing, kept| deselect(editor, viewing.aim, &kept)));
    "take-colour" "Take the colour of the selection for new shapes" ["Take Colour from Selection"] [] has_selection,
        Edit(|editor, viewing| {
            viewing.rules.colour = editor.selected_colour().unwrap_or(viewing.rules.colour);
            Ok(())
        });
    "select-any-kind" "Any kind can be selected" ["All Types"] [] always, Look(|viewing| viewing.kinds = Kinds::ALL);
    "select-no-kind" "No kind can be selected" ["Nothing"] [] always, Look(|viewing| viewing.kinds = Kinds::NONE);
    "hide" "Hide" ["Hide Selection"] ["Alt+H"] has_selection, Edit(|editor, _| editor.hide());
    "show-selected" "Show again" ["Show"] ["Alt+Shift+H"] has_selection, Edit(|editor, _| editor.show_selected());
    "show-all" "Show everything" ["Show All"] [] has_hidden, Edit(|editor, _| editor.show_all());
    "show-only" "Show only this" ["Draw Selection"] [] has_selection, Edit(|editor, _| editor.show_only());
    "show-until" "Show only up to this line" ["Draw Until Selection"] [] has_selection,
        Edit(|editor, _| editor.show_until());
    "aim-points" "Select points" ["Vertices"] ["F2"] always, choose!(|viewing| viewing.aim => Aim::Points);
    "aim-faces" "Select faces" ["Surfaces"] ["F3"] always, choose!(|viewing| viewing.aim => Aim::Faces);
    "aim-edges" "Select lines" ["Lines"] ["F4"] always, choose!(|viewing| viewing.aim => Aim::Edges);
    "aim-subparts" "Select subparts" ["Subfiles"] ["F5"] always, choose!(|viewing| viewing.aim => Aim::Subparts);
    "select-kind-points" "Points can be selected" ["Vertices"] [] always, choose!(|viewing| viewing.kinds.points);
    "select-kind-lines" "Lines can be selected" ["Lines"] [] always, choose!(|viewing| viewing.kinds.lines);
    "select-kind-triangles" "Triangles can be selected" ["Triangles"] [] always,
        choose!(|viewing| viewing.kinds.triangles);
    "select-kind-quads" "Quads can be selected" ["Quads"] [] always, choose!(|viewing| viewing.kinds.quads);
    "select-kind-conditionals" "Conditional lines can be selected" ["Conditional Lines"] [] always,
        choose!(|viewing| viewing.kinds.conditionals);
    "select-only-colour" "Only touching or connected things in the same colour" ["with Same Colour"] ["Alt+S"] always,
        choose!(|viewing| viewing.growth.same_colour);
    "select-through" "Select through transparent surfaces"
        ["Toggle Selection through transparent Subfiles/Objects"] [] always, choose!(|viewing| viewing.sees_through);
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
    let selected = selection.touched().filter_map(|line| document.position(line));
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

    /// The colour of the first selected line or shape that has one, in the order of the text.
    fn selected_colour(&self) -> Option<Colour> {
        let part = self.part()?;
        let (document, selection) = (part.document(), part.selection());
        let colour = |line: LineId| {
            if !selection.lines.contains(&line) {
                let shapes = self.flattened(part, &[line].into());
                return shapes.iter().find(|placed| selection.holds(placed)).map(|placed| placed.shape.colour);
            }
            match Drawn::of(document.line(line)?.meaning())? {
                Drawn::Shape(shape) => Some(shape.colour),
                Drawn::Reference(reference) => Some(reference.colour),
            }
        };
        let mut lines: Vec<_> = selection.touched().collect();
        lines.sort_by_key(|line| document.position(*line));
        lines.into_iter().find_map(colour)
    }
}
