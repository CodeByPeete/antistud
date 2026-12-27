use std::collections::{BTreeSet, HashSet};

use decimal::Decimal;
use ldraw::{Point, Shape, ShapeKind};
use mesh::Vector;

use crate::draft::{Corner, Draft, Piece, ShapeId};
use crate::rectangles::join_triangles;
use crate::settings::{Kind, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};

settings! {
    /// Cuts edges into equal parts, together with everything that shares them.
    pub struct SplitLines {
        /// How many parts every edge gets.
        parts: u32 = 2, "Parts", Kind::Whole { least: 2, most: 1000 }, "";
    }
}

/// Where an edge is cut.
pub(crate) enum Cut {
    /// At these parts of its length. They begin with 0 and end with 1.
    Parts(Vec<Decimal>),
    /// At this point.
    At(Point),
}

impl Cut {
    fn into_equal(parts: u32) -> Self {
        let step = Decimal::ONE.checked_div(Decimal::from(parts as i32)).unwrap_or(Decimal::ONE);
        let mut at = Decimal::ZERO;
        let inner = (1..parts).map(|_| {
            at = at + step;
            at
        });
        let mut all = vec![Decimal::ZERO];
        all.extend(inner);
        all.push(Decimal::ONE);
        Self::Parts(all)
    }

    /// The points on the way from one end of an edge to the other, both ends included.
    fn along(&self, a: Point, b: Point) -> Vec<Point> {
        match self {
            Self::Parts(parts) => parts.iter().map(|part| a * (Decimal::ONE - *part) + b * *part).collect(),
            Self::At(point) => vec![a, *point, b],
        }
    }

    /// The pieces of a line or a surface after the edges with `true` were cut.
    fn pieces(&self, shape: &Shape, is_cut: &[bool]) -> Vec<Shape> {
        let points = shape.points();
        if !shape.kind().is_face() {
            let ends = self.along(points[0], points[1]);
            let piece = |ends: &[Point]| Shape::new(shape.kind(), shape.colour, &[ends, &points[2..]].concat());
            return ends.windows(2).filter_map(piece).collect();
        }
        let count = points.len();
        let corner = |at: usize| points[at % count];
        let cut = |at: usize| is_cut[at % count];
        let along = |at: usize| self.along(corner(at), corner(at + 1));
        // The first edge from which on the cuts are where a pattern expects them.
        let first = |fits: &dyn Fn(usize) -> bool| (0..count).find(|at| fits(*at));
        let mut triangles = Vec::new();
        let fan = |tip: Point, line: &[Point], to: &mut Vec<[Point; 3]>| {
            to.extend(line.windows(2).map(|ends| [tip, ends[0], ends[1]]));
        };
        match is_cut.iter().filter(|is_cut| **is_cut).count() {
            1 => {
                let at = first(&cut).unwrap_or(0);
                let line = along(at);
                let pieces = line.len() - 1;
                // Cut in equal parts, both other corners of a quad get half of them.
                let near = if matches!(self, Self::Parts(_)) && count == 4 { pieces / 2 } else { pieces };
                for step in 0..pieces {
                    let tip = corner(at + if step < near { count - 1 } else { 2 });
                    // With which corner a triangle begins can decide how it is joined afterwards.
                    triangles.push(match self {
                        Self::At(_) if step == 0 => [tip, line[0], line[1]],
                        _ => [line[step], line[step + 1], tip],
                    });
                }
                if count == 4 {
                    triangles.push([line[near], corner(at + 2), corner(at + 3)]);
                }
            }
            2 if count == 3 => {
                let at = first(&|at| cut(at) && cut(at + 2)).unwrap_or(0);
                let (left, right) = (along(at), self.along(corner(at), corner(at + 2)));
                triangles.push([corner(at), left[1], right[1]]);
                for step in 1..left.len() - 1 {
                    triangles.push([right[step + 1], right[step], left[step]]);
                    triangles.push([left[step], left[step + 1], right[step + 1]]);
                }
            }
            2 => match first(&|at| cut(at) && cut(at + 1)) {
                Some(at) => {
                    fan(corner(at + 3), &along(at), &mut triangles);
                    fan(corner(at + 3), &along(at + 1), &mut triangles);
                }
                None => {
                    let at = first(&cut).unwrap_or(0);
                    let (near, far) = (along(at), self.along(corner(at + 3), corner(at + 2)));
                    for step in 0..near.len() - 1 {
                        triangles.push([far[step], near[step], near[step + 1]]);
                        triangles.push([near[step + 1], far[step + 1], far[step]]);
                    }
                }
            },
            all => {
                let start = first(&|at| all == count || !cut(at + count - 1)).unwrap_or(0);
                let centre = Vector::mean(points.iter().copied()).unwrap_or_default();
                (start..start + all).for_each(|at| fan(centre, &along(at), &mut triangles));
                if all < count {
                    fan(centre, &[corner(start + all), corner(start)], &mut triangles);
                } else {
                    // The round begins at the first cut. It matters for how they are joined afterwards.
                    triangles.rotate_left(1);
                }
            }
        }
        triangles.into_iter().map(|corners| Shape::triangle(shape.colour, corners)).collect()
    }
}

/// Cuts edges in all shapes of the part itself. The new triangles are joined to quads again where they can be. Tells
/// how many shapes were cut.
pub(crate) fn split_edges(draft: &mut Draft, edges: &HashSet<[Corner; 2]>, cut: &Cut) -> usize {
    let is_cut = |piece: &Piece| -> Vec<bool> { piece.edges().map(|[a, b]| edges.contains(&pair(a, b))).collect() };
    let users = edges.iter().flat_map(|edge| draft.at(edge[0]));
    let users = users.filter(|(_, piece)| piece.is_own() && is_cut(piece).contains(&true));
    // Triangles go first, as the order decides which ones are joined.
    let users: BTreeSet<(ShapeKind, ShapeId)> = users.map(|(id, piece)| (piece.shape.kind(), id)).collect();
    let mut triangles = Vec::new();
    for (kind, id) in &users {
        let Some(piece) = draft.get(*id) else { continue };
        let pieces = cut.pieces(&piece.shape, &is_cut(piece));
        let new = draft.swap(*id, pieces);
        if kind.is_face() {
            triangles.extend(new);
        }
    }
    join_triangles(draft, &triangles);
    users.len()
}

/// An edge, from whichever end.
pub(crate) fn pair(a: Corner, b: Corner) -> [Corner; 2] {
    [a.min(b), a.max(b)]
}

impl Operation for SplitLines {
    const ID: &'static str = "split-lines";
    const TITLE: &'static str = "Split lines";
    const SECTION: Section = Section::Edges;
    const FORMERLY: &'static [&'static str] = &["Split edges"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let selected = draft.selected(input.selection);
        let points: HashSet<_> = input.selection.points.values().filter_map(|point| draft.corner(*point)).collect();
        let of_shapes = selected.iter().filter_map(|id| draft.get(*id)).flat_map(Piece::edges);
        let at_points = points.iter().flat_map(|corner| draft.at(*corner)).flat_map(|(_, piece)| piece.edges());
        let between = at_points.filter(|edge| edge.iter().all(|corner| points.contains(corner)));
        let edges: HashSet<_> = of_shapes.chain(between).map(|[a, b]| pair(a, b)).filter(|[a, b]| a != b).collect();
        if edges.is_empty() {
            return Err(Refusal::NeedsSelection("lines, surfaces or both ends of an edge".into()));
        }
        let shapes = split_edges(&mut draft, &edges, &Cut::into_equal(self.parts));
        let counts = vec![Count::new(edges.len(), "edge split", "edges split"), Count::new(shapes, "shape", "shapes")];
        Ok(Output { edit: draft.finish(input), select: Select::These(<_>::default()), counts, ..Output::default() })
    }
}
