use decimal::{Decimal, Tidy};
use ldraw::{Change, Edit, Meaning, Point};
use mesh::{Matrix, Placement, Vector};

use crate::Selection;
use crate::settings::{Axes, Kind, Start, Unit, choice, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};

type Frame = Placement<Decimal>;

const TURN: Kind =
    Kind::Number { least: Decimal::new(-1_000_000, 0), most: Decimal::new(1_000_000, 0), unit: Unit::Angle };
const TIMES: Kind = Kind::Whole { least: 1, most: 1000 };
const FRAME_HELP: &str = "The origin and the axes that count: those of the part or of the handle.";
const NEIGHBOURS_HELP: &str = "Shapes that share a point follow with it.";
const COPY_HELP: &str = "What is selected stays, a copy changes.";

choice! {
    /// One of the three axes.
    pub enum Axis {
        /// To the right.
        X = "x", "X";
        /// Down.
        Y = "y", "Y";
        /// Away.
        Z = "z", "Z";
    }
}

choice! {
    /// Two of the three axes.
    pub enum AxisPair {
        /// X and Y.
        XY = "xy", "X and Y";
        /// X and Z.
        XZ = "xz", "X and Z";
        /// Y and Z.
        YZ = "yz", "Y and Z";
    }
}

settings! {
    /// Moves what is selected by an exact distance.
    pub struct Move {
        /// How far along each axis.
        by: Point = Point::ZERO, "Distance", Kind::Point, "";
        /// Whose axes count.
        frame: Frame = Frame::IDENTITY, "Along", Kind::Frame, FRAME_HELP;
        /// How often.
        times: u32 = 1, "Times", TIMES, "";
        /// Whether the original stays.
        copy: bool = false, "Make copies", Kind::Switch, COPY_HELP;
        /// Whether shapes with common points follow.
        neighbours: bool = false, "Move neighbours too", Kind::Switch, NEIGHBOURS_HELP,
            when "copy" = ["false"], start Start::Neighbours;
    }
}

settings! {
    /// Turns what is selected by an exact angle.
    pub struct Rotate {
        /// How far.
        angle: Decimal = Decimal::ZERO, "Angle", TURN, "";
        /// Around what.
        axis: Axis = Axis::X, "Around", Axis::KIND, "";
        /// Where the axis is.
        frame: Frame = Frame::IDENTITY, "Centre", Kind::Frame, FRAME_HELP;
        /// How often.
        times: u32 = 1, "Times", TIMES, "";
        /// Whether the original stays.
        copy: bool = false, "Make copies", Kind::Switch, COPY_HELP;
        /// Whether shapes with common points follow.
        neighbours: bool = false, "Move neighbours too", Kind::Switch, NEIGHBOURS_HELP,
            when "copy" = ["false"], start Start::Neighbours;
    }
}

settings! {
    /// Makes what is selected larger or smaller, or mirrors it.
    pub struct Scale {
        /// How much along each axis.
        by: Point = Vector([Decimal::ONE; 3]), "Factor", Kind::Point, "A negative factor mirrors.";
        /// What stays in place, and whose axes count.
        frame: Frame = Frame::IDENTITY, "Centre", Kind::Frame, FRAME_HELP;
        /// Whether the original stays.
        copy: bool = false, "Make a copy", Kind::Switch, COPY_HELP;
        /// Whether shapes with common points follow.
        neighbours: bool = false, "Move neighbours too", Kind::Switch, NEIGHBOURS_HELP,
            when "copy" = ["false"], start Start::Neighbours;
    }
}

settings! {
    /// Gives everything that is selected the same coordinates.
    pub struct SetCoordinates {
        /// The coordinates.
        to: Point = Point::ZERO, "To", Kind::Point, "", start Start::LastPoint;
        /// Which of them change.
        axes: Axes = Axes([false; 3]), "Change", Kind::Axes, "Coordinates on other axes stay.";
        /// Whose axes count.
        frame: Frame = Frame::IDENTITY, "Along", Kind::Frame, FRAME_HELP;
        /// Whether the original stays.
        copy: bool = false, "Make a copy", Kind::Switch, COPY_HELP;
        /// Whether shapes with common points follow.
        neighbours: bool = false, "Move neighbours too", Kind::Switch, NEIGHBOURS_HELP,
            when "copy" = ["false"], start Start::Neighbours;
    }
}

settings! {
    /// Exchanges two coordinates of everything that is selected.
    pub struct SwapAxes {
        /// Which ones.
        axes: AxisPair = AxisPair::XY, "Swap", AxisPair::KIND, "";
        /// Whose axes count.
        frame: Frame = Frame::IDENTITY, "Centre", Kind::Frame, FRAME_HELP;
        /// Whether the original stays.
        copy: bool = false, "Make a copy", Kind::Switch, COPY_HELP;
        /// Whether shapes with common points follow.
        neighbours: bool = false, "Move neighbours too", Kind::Switch, NEIGHBOURS_HELP,
            when "copy" = ["false"], start Start::Neighbours;
    }
}

/// How something is put somewhere else.
struct Placing {
    frame: Frame,
    times: u32,
    copy: bool,
    neighbours: bool,
}

impl Placing {
    /// Does it, seen from the frame.
    fn run(self, input: &Input<'_>, by: Frame) -> Result<Output, Refusal> {
        // Cleaning up would undo the very smallest steps.
        let is_tiny = |value: &Decimal| !value.is_zero() && value.abs() < Decimal::new(1, 3);
        let tidy = if by.offset.0.iter().any(is_tiny) { Tidy::Fine } else { Tidy::Usual };
        let grip = input.grip(self.neighbours && !self.copy, tidy);
        if grip.is_empty() {
            return Err(Refusal::NeedsSelection("what you want to change".into()));
        }
        // Files must not become flat, so they keep their size along an axis on which everything else gets one value.
        let mut files = by.matrix;
        for (axis, row) in files.0.iter_mut().enumerate().filter(|(_, row)| **row == Point::ZERO) {
            row[axis] = Decimal::ONE;
        }
        // A frame that flattens isn't a valid setting, so there always is a way back.
        let back = self.frame.inverse().unwrap_or_default();
        let by = self.frame * by * back;
        let files = self.frame.matrix * files * back.matrix;
        let steps = std::iter::successors(Some((by, files)), |(now, turned)| Some((by * *now, files * *turned)));
        let steps = steps.take(self.times as usize);
        if self.copy {
            let texts: Vec<_> = steps.flat_map(|(by, files)| copied(input, grip.flattened(&by, files))).collect();
            let counts = vec![Count::new(texts.len(), "new line", "new lines")];
            let edit = Edit { changes: vec![Change::Insert(input.place, texts)] };
            return Ok(Output { edit, select: Select::Added, counts });
        }
        let (by, files) = steps.last().unwrap_or_default();
        let edit = if by == Frame::IDENTITY { Edit::default() } else { grip.flattened(&by, files) };
        let counts = vec![Count::new(edit.changes.len(), "changed line", "changed lines")];
        Ok(Output {
            edit,
            select: Select::These(Selection { points: grip.moved_points(&by), ..input.selection.clone() }),
            counts,
        })
    }
}

/// The lines that an Edit makes out of others, as new ones. A reference that is turned inside out takes the line that
/// says so along.
fn copied(input: &Input<'_>, edit: Edit) -> Vec<String> {
    let is_inverted = |line| {
        let before = input.document.position(line).and_then(|at| input.document.line_at(at.checked_sub(1)?));
        before.is_some_and(|before| *before.meaning() == Meaning::InvertNext)
    };
    let lines = edit.changes.into_iter().filter_map(|change| match change {
        Change::Replace(line, text) => Some((is_inverted(line).then(|| "0 BFC INVERTNEXT".to_owned()), text)),
        Change::Reshape(_, shape) => Some((None, shape.to_string())),
        _ => None,
    });
    lines.flat_map(|(invert, text)| invert.into_iter().chain([text])).collect()
}

impl Operation for Move {
    const ID: &'static str = "move";
    const TITLE: &'static str = "Move";
    const SECTION: Section = Section::Place;
    const FORMERLY: &'static [&'static str] = &["Translate Selection"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let placing = Placing { frame: self.frame, times: self.times, copy: self.copy, neighbours: self.neighbours };
        placing.run(input, Placement::at(self.by))
    }
}

impl Operation for Rotate {
    const ID: &'static str = "rotate";
    const TITLE: &'static str = "Rotate";
    const SECTION: Section = Section::Place;
    const FORMERLY: &'static [&'static str] = &["Rotate Selection"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let placing = Placing { frame: self.frame, times: self.times, copy: self.copy, neighbours: self.neighbours };
        let (sin, cos) = turn(self.angle);
        // The two axes that turn into each other.
        let (from, to) = match self.axis {
            Axis::X => (1, 2),
            Axis::Y => (2, 0),
            Axis::Z => (0, 1),
        };
        let mut matrix = Matrix::IDENTITY;
        (matrix.0[from][from], matrix.0[to][to]) = (cos, cos);
        (matrix.0[to][from], matrix.0[from][to]) = (sin, -sin);
        placing.run(input, Placement { matrix, offset: Point::ZERO })
    }
}

/// Sine and cosine of an angle in degrees; quarter turns are exact.
pub fn turn(degrees: Decimal) -> (Decimal, Decimal) {
    let (one, zero) = (Decimal::ONE, Decimal::ZERO);
    let rest = degrees.checked_rem(Decimal::new(360, 0)).unwrap_or_default();
    let rest = if rest.is_negative() { rest + Decimal::new(360, 0) } else { rest };
    for (at, exact) in [(zero, one), (one, zero), (zero, -one), (-one, zero)].into_iter().enumerate() {
        if rest == Decimal::new(90 * at as i128, 0) {
            return exact;
        }
    }
    let radians = degrees.checked_div(Decimal::new(180, 0)).unwrap_or_default() * Decimal::PI;
    (radians.sin(), radians.cos())
}

impl Operation for Scale {
    const ID: &'static str = "scale";
    const TITLE: &'static str = "Scale";
    const SECTION: Section = Section::Place;
    const FORMERLY: &'static [&'static str] = &["Scale Selection"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let placing = Placing { frame: self.frame, times: 1, copy: self.copy, neighbours: self.neighbours };
        placing.run(input, Placement { matrix: Matrix::scale(self.by), offset: Point::ZERO })
    }
}

impl Operation for SetCoordinates {
    const ID: &'static str = "set-coordinates";
    const TITLE: &'static str = "Set X, Y, Z";
    const SECTION: Section = Section::Place;
    const FORMERLY: &'static [&'static str] = &["Set X/Y/Z"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let placing = Placing { frame: self.frame, times: 1, copy: self.copy, neighbours: self.neighbours };
        let ones = Vector([Decimal::ONE; 3]);
        let matrix = Matrix::scale(self.axes.choose(Point::ZERO, ones));
        placing.run(input, Placement { matrix, offset: self.axes.choose(self.to, Point::ZERO) })
    }
}

impl Operation for SwapAxes {
    const ID: &'static str = "swap-axes";
    const TITLE: &'static str = "Swap axes";
    const SECTION: Section = Section::Place;
    const FORMERLY: &'static [&'static str] = &["Swap X/Y/Z"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let placing = Placing { frame: self.frame, times: 1, copy: self.copy, neighbours: self.neighbours };
        let [x, y, z] = Vector::AXES;
        let rows = match self.axes {
            AxisPair::XY => [y, x, z],
            AxisPair::XZ => [z, y, x],
            AxisPair::YZ => [x, z, y],
        };
        placing.run(input, Placement { matrix: Matrix(rows), offset: Point::ZERO })
    }
}
