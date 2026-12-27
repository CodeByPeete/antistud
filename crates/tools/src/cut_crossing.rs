use std::collections::{BTreeSet, HashSet};

use ldraw::{Change, Colour, Drawn, Edit, Placed, Point, Shape, ShapeKind};
use mesh::crossing::{distance_along, inner_point, meeting_points, piercing, triangles};
use mesh::{Bounds, BoxTree, Divided, Division, Join, Vector, VertexKey};

use crate::Selection;
use crate::crossing::{bounds, farthest};
use crate::settings::{Kind, Lines, Start, settings};
use crate::sound::{rounded_point, sound};
use crate::tool::{Count, Hidden, Input, Operation, Output, Refusal, Section, Select};

/// Shorter cuts don't count.
const SAME: f64 = 1e-4;
/// Places of new coordinates.
const PLACES: i32 = 6;
/// Where pieces of edges look for bodies around them: in a direction that is hardly ever along a surface.
const ASIDE: Vector = Vector([1.34, -0.77, 2.0]);

settings! {
    /// Cuts selected surfaces and lines where other surfaces go through them.
    pub struct CutCrossing {
        /// Whether the shapes of used files cut too.
        subfiles: bool = true, "Subfiles cut too", Kind::Switch, "";
        /// Whether pieces get colours that say where they are.
        colours: bool = false, "Colour by position", Kind::Switch,
            "Surfaces: 11 inside of a body, 14 outside, 7 not known. Lines: 1, 28 and 0.";
        /// Whether only the result is shown afterwards.
        alone: bool = false, "Hide the rest", Kind::Switch, "Hides all other surfaces and subfiles.";
        /// Lines that cut nothing.
        hidden: Lines = Lines::default(), "Hidden lines", Kind::Text, "What isn't shown doesn't cut.", start Start::Hidden;
    }
}

/// Surfaces that cut others.
pub(crate) struct Knives {
    faces: Vec<Vec<Point>>,
    tree: BoxTree,
}

impl Knives {
    pub(crate) fn new(faces: Vec<Vec<Point>>) -> Self {
        let boxes: Vec<Bounds> = faces.iter().map(|face| bounds(face).grown(SAME)).collect();
        Self { faces, tree: BoxTree::new(&boxes) }
    }

    fn near(&self, points: &[Point]) -> impl Iterator<Item = &[Point]> {
        self.tree.touching(&bounds(points)).into_iter().map(|at| &self.faces[at][..])
    }

    /// The pieces of a shape. Nothing if no surface meets it.
    pub(crate) fn cut(&self, shape: &Shape) -> Option<Vec<Shape>> {
        let pieces: Vec<Shape> = match (shape.kind(), shape.points()) {
            (ShapeKind::Line, [a, b]) => {
                self.cut_line([*a, *b])?.into_iter().map(|ends| Shape::line(shape.colour, ends)).collect()
            }
            (ShapeKind::Conditional, [a, b, controls @ ..]) => {
                let controls = <[Point; 2]>::try_from(controls).ok()?;
                let pieces = self.cut_line([*a, *b])?.into_iter();
                pieces.map(|ends| Shape::conditional(shape.colour, ends, controls)).collect()
            }
            (ShapeKind::Triangle | ShapeKind::Quad, corners) => {
                self.cut_face(corners)?.into_iter().map(|corners| Shape::triangle(shape.colour, corners)).collect()
            }
            _ => return None,
        };
        let mut seen = HashSet::new();
        let pieces = pieces.into_iter().map(|piece| piece.map(|point| rounded_point(point, PLACES)));
        let is_new =
            |piece: &Shape| seen.insert(piece.points().iter().copied().map(VertexKey::new).collect::<BTreeSet<_>>());
        let pieces: Vec<Shape> = pieces.filter_map(sound).filter(is_new).collect();
        (!pieces.is_empty()).then_some(pieces)
    }

    fn cut_line(&self, ends: [Point; 2]) -> Option<Vec<[Point; 2]>> {
        let hit = |face: &[Point]| triangles(face).find_map(|corners| piercing(ends, corners));
        let hits: Vec<Point> = self.near(&ends).filter_map(hit).collect();
        (!hits.is_empty()).then(|| split(ends, hits))
    }

    fn cut_face(&self, corners: &[Point]) -> Option<Vec<[Point; 3]>> {
        let [a, b, c, ..] = corners else { return None };
        let front = (*b - *a).cross(*c - *a).real();
        let mut division = Division::new(front, corners)?;
        let mut cuts = self.near(corners).filter_map(|face| farthest(&meeting_points(corners, face), SAME)).peekable();
        cuts.peek()?;
        cuts.for_each(|ends| division.line(ends));
        let Divided { points, triangles, .. } = division.divide(Join::InOrder);
        Some(triangles.into_iter().map(|corners| corners.map(|at| points[at])).collect())
    }
}

/// The pieces of a line between its ends and points on it.
fn split([start, end]: [Point; 2], mut between: Vec<Point>) -> Vec<[Point; 2]> {
    between.sort_by_cached_key(|point| (*point - start).dot(end - start));
    let mut stops = vec![start];
    between.retain(|point| ![start, end].map(VertexKey::new).contains(&VertexKey::new(*point)));
    stops.extend(between);
    stops.push(end);
    stops.dedup_by_key(|point| VertexKey::new(*point));
    stops.windows(2).map(|ends| [ends[0], ends[1]]).collect()
}

/// Whether a point is inside of a body: a line through it leaves the body once more than it enters on either side.
/// Nothing if the two sides disagree, because the surfaces around it have gaps.
fn is_inside(point: Vector, direction: Vector, faces: &[Vec<Vector>]) -> Option<bool> {
    let direction = direction.unit()?;
    let hits = faces.iter().filter_map(|face| triangles(face).find_map(|half| distance_along(point, direction, half)));
    let (mut ahead, mut behind) = (0, 0);
    for distance in hits.filter(|distance| distance.abs() > SAME) {
        *(if distance > 0.0 { &mut ahead } else { &mut behind }) += 1;
    }
    (ahead % 2 == behind % 2).then_some(ahead % 2 == 1)
}

/// The colour that says where a piece is.
fn colour(piece: &Shape, faces: &[Vec<Vector>]) -> Colour {
    let points: Vec<Vector> = piece.points().iter().map(|point| point.real()).collect();
    let (place, codes) = match points[..] {
        [a, b, c] => (is_inside(inner_point([a, b, c]), (b - a).cross(c - a), faces), [11, 14, 7]),
        _ => (is_inside(inner_point([points[0], points[1], points[1]]), ASIDE, faces), [1, 28, 0]),
    };
    Colour::Code(
        codes[match place {
            Some(true) => 0,
            Some(false) => 1,
            None => 2,
        }],
    )
}

impl Operation for CutCrossing {
    const ID: &'static str = "cut-crossing";
    const TITLE: &'static str = "Cut where faces cross";
    const SECTION: Section = Section::Cut;
    const FORMERLY: &'static [&'static str] = &["Intersector"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let can_cut = |kind| matches!(kind, ShapeKind::Line | ShapeKind::Conditional) || ShapeKind::is_face(kind);
        let selected: Vec<_> = input.selected_shapes().filter(|(_, shape)| can_cut(shape.kind())).collect();
        if selected.is_empty() {
            return Err(Refusal::NeedsSelection("surfaces or lines".into()));
        }
        let shapes = input.flattened().shapes;
        let keys = |shape: &Shape| shape.points().iter().map(|point| VertexKey::new(*point)).collect::<Vec<_>>();
        let selected_faces = selected.iter().filter(|(_, shape)| shape.kind().is_face());
        let corners: HashSet<VertexKey> = selected_faces.flat_map(|(_, shape)| keys(shape)).collect();
        // Surfaces that share a point with the selection are its surroundings and don't cut it.
        let is_knife = |placed: &&Placed| {
            placed.shape.kind().is_face()
                && !self.hidden.0.contains(&placed.line)
                && (self.subfiles || placed.inside.is_none())
                && !keys(&placed.shape).iter().any(|key| corners.contains(key))
        };
        let knives = Knives::new(shapes.iter().filter(is_knife).map(|placed| placed.shape.points().to_vec()).collect());
        let faces = shapes.iter().filter(|placed| self.colours && placed.shape.kind().is_face());
        let faces = faces.map(|placed| placed.shape.points().iter().map(|point| point.real()).collect());
        let faces: Vec<Vec<Vector>> = faces.collect();

        let mut changes = Vec::new();
        let mut removed = BTreeSet::new();
        let mut pieces = Vec::new();
        for (at, (line, shape)) in selected.iter().enumerate() {
            (input.progress)(at as f32 / selected.len() as f32);
            if let Some(cut) = knives.cut(shape) {
                pieces.extend(cut);
                removed.insert(*line);
                changes.push(Change::Remove(*line));
            }
        }
        if self.colours {
            pieces.iter_mut().for_each(|piece| piece.colour = colour(piece, &faces));
        }
        pieces.sort_by_key(|piece| piece.points().len() != 3);
        let count = |points| pieces.iter().filter(|piece| piece.points().len() == points).count();
        let counts = vec![
            Count::new(count(3), "triangle", "triangles"),
            Count::new(count(2), "line", "lines"),
            Count::new(count(4), "conditional line", "conditional lines"),
        ];
        if !pieces.is_empty() {
            changes.push(Change::Insert(input.place, pieces.iter().map(ToString::to_string).collect()));
        }
        let hide = self.alone.then(|| {
            let rest = input.document.lines().filter(|line| match Drawn::of(line.meaning()) {
                Some(Drawn::Shape(shape)) => shape.kind().is_face(),
                Some(Drawn::Reference(_)) => true,
                None => false,
            });
            let mut lines = self.hidden.0.clone();
            lines.extend(rest.map(|line| line.id()).filter(|line| !removed.contains(line)));
            Hidden { lines, added: BTreeSet::new() }
        });
        Ok(Output {
            edit: Edit { changes },
            select: Select::These(Selection::default()),
            hide,
            counts,
            ..Output::default()
        })
    }
}
