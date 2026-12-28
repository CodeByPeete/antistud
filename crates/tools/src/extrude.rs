use std::collections::{BTreeMap, BTreeSet};

use decimal::Decimal;
use ldraw::{Change, Colour, Edit, Placed, Point, Shape, ShapeKind};
use mesh::VertexKey;

use crate::Scope;
use crate::settings::{Kind, Unit, choice, settings};
use crate::sound::sound;
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};
use crate::transform::Axis;

/// A wall bent by more than this, in degrees, is divided into two triangles.
const BENT: f64 = 0.5;

choice! {
    /// Where the far edge of a wall is.
    pub enum Toward {
        /// A distance along the axis.
        Along = "along", "By a distance";
        /// On the other side of a plane.
        Mirrored = "mirrored", "Mirrored at a plane";
        /// On a plane.
        Plane = "plane", "Up to a plane";
        /// A distance further away from the axis.
        Outward = "outward", "Away from the axis";
    }
}

settings! {
    /// Draws walls out of the selected lines.
    pub struct Extrude {
        /// Where to.
        toward: Toward = Toward::Along, "Extrude", Toward::KIND, "";
        /// The axis.
        axis: Axis = Axis::Y, "Axis", Axis::KIND, "";
        /// How far, or where the plane is.
        distance: Decimal = Decimal::ZERO, "Distance or position",
            Kind::Number { least: Decimal::new(-1_000_000, 0), most: Decimal::new(1_000_000, 0), unit: Unit::Length },
            "How far the walls go, or where the plane is on the axis.";
        /// Walls that meet at a smaller angle are a round surface.
        round: Decimal = Decimal::new(30, 0), "Round up to",
            Kind::Number { least: Decimal::ZERO, most: Decimal::new(180, 0), unit: Unit::Angle },
            "Walls that meet at a smaller angle get a conditional line in between, others an edge.";
    }
}

/// A point without traces of calculation. Its digits stay as they are otherwise, or walls would not meet their lines.
fn rounded(point: Point) -> Point {
    point.map(|value| value.round_places(6))
}

/// Lines that follow each other: at least two points. A closed one ends where it begins.
type Chain = Vec<Point>;

/// Joins lines to chains. Where one or more than two lines meet, chains end.
fn chains(lines: &[[Point; 2]]) -> Vec<Chain> {
    let mut at: BTreeMap<VertexKey, Vec<usize>> = BTreeMap::new();
    for (number, line) in lines.iter().enumerate() {
        line.iter().for_each(|point| at.entry(VertexKey::new(*point)).or_default().push(number));
    }
    let mut used = BTreeSet::new();
    let mut chains = Vec::new();
    for (number, [start, end]) in lines.iter().enumerate() {
        if !used.insert(number) {
            continue;
        }
        let mut chain = vec![*start, *end];
        // On from the end, then back from the start, so that a chain has the direction of its first line.
        for _ in 0..2 {
            while let Some([a, b]) = chain.last().map(|end| &at[&VertexKey::new(*end)][..])
                && let Some(next) = [a, b].into_iter().find(|next| !used.contains(*next))
            {
                used.insert(*next);
                let [a, b] = lines[*next];
                let is_forward = chain.last().is_some_and(|end| VertexKey::new(*end) == VertexKey::new(a));
                chain.push(if is_forward { b } else { a });
            }
            chain.reverse();
        }
        chains.push(chain);
    }
    chains
}

impl Extrude {
    /// Where the far edge of a wall is, for a point of the near one.
    fn far(&self, point: Point) -> Point {
        let axis = self.axis as usize;
        let mut far = point;
        match self.toward {
            Toward::Along => far[axis] = point[axis] + self.distance,
            Toward::Mirrored => far[axis] = self.distance * Decimal::TWO - point[axis],
            Toward::Plane => far[axis] = self.distance,
            Toward::Outward => {
                let mut away = point;
                away[axis] = Decimal::ZERO;
                if let Some(direction) = away.unit() {
                    far = point + direction * self.distance;
                }
            }
        }
        far
    }

    /// An edge or a conditional line between two walls that end at `before` and `after`.
    fn seam(&self, ends: [Point; 2], [before, after]: [Point; 2]) -> Shape {
        let [near, far] = ends;
        let normals = [(far - near).cross(after - near), (before - near).cross(far - near)];
        // A wall without area is no neighbour.
        let is_wall = normals.iter().all(|normal| normal.dot(*normal) > Decimal::new(1, 12));
        if is_wall && normals[0].angle(normals[1]) < self.round.to_f64() {
            Shape::conditional(Colour::EDGE, ends, [after, before])
        } else {
            Shape::line(Colour::EDGE, ends)
        }
    }

    fn wall(&self, [a, b]: [Point; 2], shapes: &mut Vec<Shape>) {
        let [d, c] = [self.far(a), self.far(b)];
        let bend = (b - a).cross(c - a).angle((c - a).cross(d - a));
        let is_flat = [a, b].map(VertexKey::new) == [d, c].map(VertexKey::new);
        if is_flat {
            return;
        }
        if VertexKey::new(a) == VertexKey::new(d) || VertexKey::new(b) == VertexKey::new(c) || bend <= BENT {
            // Two corners at the same place leave a triangle.
            shapes.push(Shape::quad(Colour::MAIN, [a, b, c, d]));
            return;
        }
        shapes.push(Shape::triangle(Colour::MAIN, [a, b, c]));
        shapes.push(Shape::triangle(Colour::MAIN, [a, c, d]));
        shapes.push(self.seam([a, c], [d, b]));
    }
}

impl Operation for Extrude {
    const ID: &'static str = "extrude";
    const TITLE: &'static str = "Extrude";
    const SECTION: Section = Section::Make;
    const FORMERLY: &'static [&'static str] = &["YTruder"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let shapes = input.flattened().shapes;
        let is_line =
            |placed: &&Placed| placed.shape.kind() == ShapeKind::Line && input.is_in(Scope::Selection, placed);
        let lines = shapes.iter().filter(is_line).map(|placed| placed.shape.points());
        let lines: Vec<[Point; 2]> = lines.map(|ends| [ends[0], ends[1]]).collect();
        if lines.is_empty() {
            return Err(Refusal::NeedsSelection("lines".into()));
        }
        let mut shapes = Vec::new();
        for chain in chains(&lines) {
            chain.array_windows().for_each(|line| self.wall(*line, &mut shapes));
            for [before, here, after] in chain.array_windows() {
                shapes.push(self.seam([*here, self.far(*here)], [*before, *after]));
            }
            let [first, second, .., last] = chain[..] else {
                shapes.extend(chain.iter().map(|end| Shape::line(Colour::EDGE, [*end, self.far(*end)])));
                continue;
            };
            if VertexKey::new(first) == VertexKey::new(last) {
                shapes.push(self.seam([first, self.far(first)], [chain[chain.len() - 2], second]));
            } else {
                shapes.extend([first, last].map(|end| Shape::line(Colour::EDGE, [end, self.far(end)])));
            }
        }
        let sound = shapes.into_iter().filter_map(|shape| sound(shape.map(rounded)));
        let shapes: Vec<Shape> = sound.collect();
        let faces = shapes.iter().filter(|shape| shape.kind().is_face()).count();
        let counts = vec![Count::new(faces, "surface", "surfaces"), Count::new(shapes.len() - faces, "edge", "edges")];
        let texts: Vec<String> = shapes.iter().map(ToString::to_string).collect();
        let changes = if texts.is_empty() { vec![] } else { vec![Change::Insert(input.place, texts)] };
        Ok(Output { edit: Edit { changes }, select: Select::Added, counts, ..Output::default() })
    }
}
