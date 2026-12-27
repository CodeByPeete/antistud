use decimal::{Decimal, Tidy};
use ldraw::{Colour, Edit, Point, Reference};
use mesh::{Matrix, Placement, Vector};

use crate::settings::{Kind, Start, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};

type Segment = Option<[Point; 2]>;

const AXIS_HELP: &str = "The ends of the line that shows this axis. Two axes are enough.";

settings! {
    /// Puts what is selected onto axes that are shown by two or three lines, however slanted they are.
    pub struct Slant {
        /// The line along X.
        x: Segment = None, "X axis (red line)", Kind::Segment, AXIS_HELP, start Start::Line(4);
        /// The line along Y.
        y: Segment = None, "Y axis (green line)", Kind::Segment, AXIS_HELP, start Start::Line(2);
        /// The line along Z.
        z: Segment = None, "Z axis (blue line)", Kind::Segment, AXIS_HELP, start Start::Line(1);
        /// Whether the origin is between the axes.
        centre: bool = true, "Origin in the middle", Kind::Switch,
            "Puts the origin between the first two axes and not where they meet, as rectangles need it.";
        /// Whether files forget how they were turned.
        reset: bool = true, "Straighten subparts first", Kind::Switch, "Subparts forget how they were turned before.";
        /// Whether shapes with common points follow.
        neighbours: bool = false, "Move neighbours too", Kind::Switch, "Shapes that share a point follow with it.",
            start Start::Neighbours;
    }
}

/// Two lines from the place where they come closest, the first one's end there.
fn from_corner([a, b]: [Point; 2], [c, d]: [Point; 2]) -> (Point, Point, Point) {
    let ways = [(a, b, c, d), (a, b, d, c), (b, a, c, d), (b, a, d, c)];
    let distance = |(near, _, other, _): &(Point, Point, Point, Point)| (*near - *other).dot(*near - *other);
    let nearest = ways[1..].iter().fold(ways[0], |best, way| if distance(way) < distance(&best) { *way } else { best });
    (nearest.0, nearest.1 - nearest.0, nearest.3 - nearest.2)
}

impl Slant {
    /// Where the axes put the origin and the units of x, y and z; nothing with fewer than two axes.
    fn frame(&self) -> Option<Placement<Decimal>> {
        let half = if self.centre { Decimal::new(5, 1) } else { Decimal::ONE };
        let given = [self.x, self.y, self.z];
        let missing = given.iter().position(Option::is_none);
        let mut columns = [Point::ZERO; 3];
        let corner;
        if let Some(missing) = missing {
            // Without a third line its axis is at right angles to the others and has length 1.
            let (first, second) = if missing == 0 { (1, 2) } else { (0, 3 - missing) };
            let ends;
            (ends, columns[first], columns[second]) = from_corner(given[first]?, given[second]?);
            let upright = columns[first].unit()?.cross(columns[second].unit()?).unit()?;
            columns[missing] = if missing == 1 { -upright } else { upright };
            (columns[first], columns[second]) = (columns[first] * half, columns[second] * half);
            corner = if self.centre { ends + columns[first] + columns[second] } else { ends };
        } else {
            let [x, y, z] = [given[0]?, given[1]?, given[2]?];
            let ends;
            (ends, columns[0], columns[1]) = from_corner(x, y);
            let [near, far] = if (ends - z[0]).length() <= (ends - z[1]).length() { z } else { [z[1], z[0]] };
            columns[2] = far - near;
            (columns[0], columns[2]) = (columns[0] * half, columns[2] * half);
            corner = if self.centre { ends + columns[0] + columns[2] } else { ends };
        }
        Some(Placement { matrix: Matrix::from_columns(columns), offset: corner })
    }
}

impl Operation for Slant {
    const ID: &'static str = "slanted-matrix";
    const TITLE: &'static str = "Slanted matrix";
    const SECTION: Section = Section::Place;
    const FORMERLY: &'static [&'static str] = &["SlantingMatrixProjector"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let frame = self.frame().filter(|frame| !frame.matrix.determinant().is_zero());
        let Some(frame) = frame else {
            return Err(Refusal::NeedsSelection("a red, a green or a blue line for two or three axes".into()));
        };
        // The lines that show the axes stay, or the tool couldn't be used again.
        let axes: Vec<[Point; 2]> = [self.x, self.y, self.z].into_iter().flatten().collect();
        let mut selection = input.selection.clone();
        for (line, shape) in input.selected_shapes() {
            if axes.iter().any(|ends| shape.points() == ends) {
                selection.lines.remove(&line);
            }
        }
        let grip = Input { selection: &selection, ..*input }.grip(self.neighbours, Tidy::Usual);
        let edit = if grip.is_empty() {
            Edit::default()
        } else {
            let turned = |file: &Reference| if self.reset { Matrix::IDENTITY } else { file.placement.matrix };
            let start = |file: &Reference| if self.reset { Vector::ZERO } else { file.placement.offset };
            grip.changed(
                frame.matrix.determinant().is_negative(),
                |point| frame * point,
                |file| Placement { matrix: frame.matrix * turned(file), offset: frame * start(file) },
            )
        };
        let counts = vec![Count::new(edit.changes.len(), "changed line", "changed lines")];
        let line = Reference { colour: Colour::MAIN, placement: frame, name: String::new() };
        Ok(Output { edit, select: Select::Same, counts, text: Some(line.to_string()), ..Output::default() })
    }
}
