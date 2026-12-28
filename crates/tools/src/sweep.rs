use decimal::{Decimal, Tidy};
use ldraw::{Change, Colour, Edit, Point, Shape, ShapeKind, swept};
use mesh::{Vector, VertexKey};

use crate::settings::{Kind, Unit, settings};
use crate::sound::{rounded_point, sound};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};
use crate::{Selection, keyed};

/// Places of the points that are made.
const PLACES: i32 = 6;

const fn number(least: Decimal, most: i128, unit: Unit) -> Kind {
    Kind::Number { least, most: Decimal::new(most, 0), unit }
}

settings! {
    /// Leads a shape along two paths. The colours of the selected lines tell what they are, as
    /// [`swept`](ldraw::swept) says.
    pub struct Sweep {
        /// Longer pieces of a path are divided.
        longest: Decimal = Decimal::new(100_000, 0), "Longest piece", number(Decimal::new(1, 4), 100_000, Unit::Length),
            "Select lines in colour 1 and 2 (paths), 5 (shape) and 4 (its direction, from path 1 to path 2). A second \
             shape needs 13 and 12; 7 marks corners that get an edge.";
        /// How often the shape changes.
        changes: u32 = 1, "Changes of shape", Kind::Whole { least: 1, most: 1_000_000 },
            "How often the first shape turns into the second or back.";
        /// How abruptly it changes.
        curve: Decimal = Decimal::new(10, 0), "Abruptness", number(Decimal::ONE, 100, Unit::None),
            "1 changes evenly, 10 like an S, 100 all at once.";
        /// Where a change is half done.
        centre: Decimal = Decimal::new(5, 1), "Middle of a change", number(Decimal::ZERO, 1, Unit::None), "";
        /// Where edges across the path are.
        crease: Decimal = Decimal::new(180, 0), "Edges at bends over", number(Decimal::new(-1, 0), 180, Unit::Angle),
            "-1 makes an edge at every point of the path.";
        /// How the shape turns.
        turn: Decimal = Decimal::ZERO, "Turn", number(Decimal::ZERO, 1_000_000, Unit::Angle),
            "By how much the shape turns from the start to the end.";
        /// Whether bends are evened out.
        widened: bool = false, "Keep width in bends", Kind::Switch, "";
        /// Whether surfaces face the other way.
        inverted: bool = false, "Swap front and back", Kind::Switch, "";
    }
}

impl Operation for Sweep {
    const ID: &'static str = "sweep";
    const TITLE: &'static str = "Sweep along paths";
    const SECTION: Section = Section::Make;
    const FORMERLY: &'static [&'static str] = &["PathTruder"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let shapes: Vec<_> = input.selected_shapes().map(|(_, shape)| shape).collect();
        if !shapes.iter().any(|shape| shape.kind() == ShapeKind::Line) {
            return Err(Refusal::NeedsSelection("the lines of two paths and of a shape".into()));
        }
        let Self { longest, changes, curve, centre, crease, turn, widened, inverted } = *self;
        let sweep = mesh::Sweep { longest, changes, curve, centre, turn, widened, inverted };
        let made = swept(shapes, &sweep).map_err(|why| Refusal::Impossible(why.into()))?;

        let across = made.places.into_iter().filter(|(bend, _)| *bend > crease.to_f64()).flat_map(|(_, shape)| shape);
        let edges = made.edges.into_iter().chain(across).map(|ends| Shape::line(Colour::EDGE, ends.map(exact)));
        let faces = made.faces.into_iter().filter_map(|corners| {
            let corners: Vec<_> = corners.into_iter().map(exact).collect();
            let kind = if corners.len() == 3 { ShapeKind::Triangle } else { ShapeKind::Quad };
            Shape::new(kind, Colour::MAIN, &corners)
        });
        let made: Vec<_> = edges.chain(faces).filter_map(sound).collect();
        let round = |point: Point| rounded_point(point, PLACES);
        // Lines that share a point with the result follow where rounding moves it, so that they still do.
        let points = made.iter().flat_map(Shape::points).copied();
        let shared = keyed(points.filter(|point| VertexKey::new(*point) != VertexKey::new(round(*point))));
        let shared = Selection { points: shared, ..Selection::default() };
        let mut changes = Input { selection: &shared, ..*input }
            .grip(true, Tidy::Usual)
            .changed(false, round, |whole| whole.placement)
            .changes;

        let made: Vec<_> = made.into_iter().filter_map(|shape| sound(shape.map(round))).collect();
        let edges = made.iter().filter(|shape| shape.kind() == ShapeKind::Line).count();
        let counts = vec![Count::new(made.len() - edges, "surface", "surfaces"), Count::new(edges, "edge", "edges")];
        if !made.is_empty() {
            changes.push(Change::Insert(input.place, made.iter().map(Shape::to_string).collect()));
        }
        Ok(Output { edit: Edit { changes }, select: Select::Added, counts, ..Output::default() })
    }
}

fn exact(point: Vector) -> Vector<Decimal> {
    point.map(Decimal::from_f64)
}
