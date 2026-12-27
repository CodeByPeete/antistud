use std::collections::{BTreeSet, HashSet};

use ldraw::{Colour, Drawn, Placed, Point, Shape, ShapeKind};
use mesh::crossing::{distance_along, front, inner_point, meeting_points, piercing, triangles};
use mesh::{BoxTree, Join, Vector, VertexKey, divide};

use crate::crossing::{farthest, finished};
use crate::grip::ends;
use crate::settings::{Kind, Lines, Start, settings};
use crate::tool::{Count, Hidden, Input, Operation, Output, Refusal, Section};

/// Shorter cuts don't count.
const SAME: f64 = 1e-4;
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
        let tree = BoxTree::new(&faces, SAME);
        Self { faces, tree }
    }

    fn near(&self, points: &[Point]) -> impl Iterator<Item = &[Point]> {
        self.tree.near(points).into_iter().map(|at| &self.faces[at][..])
    }

    /// The pieces of a line or a surface. Nothing if no surface meets it.
    pub(crate) fn cut(&self, shape: &Shape) -> Option<Vec<Shape>> {
        let mut pieces = if shape.kind().is_face() { self.cut_face(shape)? } else { self.cut_line(shape)? };
        let mut seen = HashSet::new();
        pieces.retain(|piece| seen.insert(keys(piece).collect::<BTreeSet<_>>()));
        (!pieces.is_empty()).then_some(pieces)
    }

    fn cut_line(&self, line: &Shape) -> Option<Vec<Shape>> {
        let [start, end] = ends(line).try_into().ok()?;
        let hit = |face: &[Point]| triangles(face).find_map(|corners| piercing([start, end], corners));
        let mut stops: Vec<Point> = self.near(&[start, end]).filter_map(hit).collect();
        if stops.is_empty() {
            return None;
        }
        stops.retain(|stop| ![start, end].map(VertexKey::new).contains(&VertexKey::new(*stop)));
        stops.sort_by_cached_key(|stop| (*stop - start).dot(end - start));
        stops.insert(0, start);
        stops.push(end);
        let pieces = stops.windows(2).filter_map(|ends| {
            let mut piece = line.clone();
            piece.points_mut()[..2].copy_from_slice(ends);
            finished(piece)
        });
        Some(pieces.collect())
    }

    fn cut_face(&self, face: &Shape) -> Option<Vec<Shape>> {
        let corners = face.points();
        let cuts = self.near(corners).filter_map(|knife| farthest(&meeting_points(corners, knife), SAME));
        let cuts: Vec<[Point; 2]> = cuts.collect();
        if cuts.is_empty() {
            return None;
        }
        let area = divide(front(triangles(corners).next()?).real(), corners, cuts, Join::InOrder)?;
        let pieces = area.triangles.iter().map(|corners| corners.map(|at| area.points[at]));
        Some(pieces.filter_map(|corners| finished(Shape::triangle(face.colour, corners))).collect())
    }
}

fn keys(shape: &Shape) -> impl Iterator<Item = VertexKey> {
    shape.points().iter().map(|point| VertexKey::new(*point))
}

/// Whether a point is inside of a body: a line through it leaves the body once more than it enters on either side.
/// Nothing if the two sides disagree, because the surfaces around it have gaps.
fn is_inside(point: Vector, direction: Vector, faces: &[Vec<Vector>]) -> Option<bool> {
    let direction = direction.unit()?;
    let hits = faces.iter().filter_map(|face| triangles(face).find_map(|half| distance_along(point, direction, half)));
    let (ahead, behind): (Vec<f64>, Vec<f64>) =
        hits.filter(|distance| distance.abs() > SAME).partition(|distance| *distance > 0.0);
    (ahead.len() % 2 == behind.len() % 2).then_some(ahead.len() % 2 == 1)
}

/// The colour that says where a piece is.
fn colour(piece: &Shape, faces: &[Vec<Vector>]) -> Colour {
    let points: Vec<Vector> = piece.points().iter().map(|point| point.real()).collect();
    let (corners, direction, [inside, outside, unknown]) = match points[..] {
        [a, b, c] => ([a, b, c], front([a, b, c]), [11, 14, 7]),
        _ => ([points[0], points[1], points[1]], ASIDE, [1, 28, 0]),
    };
    let place = is_inside(inner_point(corners), direction, faces);
    Colour::Code(place.map_or(unknown, |is_inside| if is_inside { inside } else { outside }))
}

impl Operation for CutCrossing {
    const ID: &'static str = "cut-crossing";
    const TITLE: &'static str = "Cut where faces cross";
    const SECTION: Section = Section::Cut;
    const FORMERLY: &'static [&'static str] = &["Intersector"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let can_cut = |kind: ShapeKind| kind.is_face() || matches!(kind, ShapeKind::Line | ShapeKind::Conditional);
        let selected: Vec<_> = input.selected_shapes().filter(|(_, shape)| can_cut(shape.kind())).collect();
        if selected.is_empty() {
            return Err(Refusal::NeedsSelection("surfaces or lines".into()));
        }
        let mut faces = input.flattened().shapes;
        faces.retain(|placed| placed.shape.kind().is_face());
        let selected_faces = selected.iter().filter(|(_, shape)| shape.kind().is_face());
        let corners: HashSet<VertexKey> = selected_faces.flat_map(|(_, shape)| keys(shape)).collect();
        // Surfaces that share a point with the selection are its surroundings and don't cut it.
        let is_knife = |placed: &&Placed| {
            !self.hidden.0.contains(&placed.line)
                && (self.subfiles || placed.inside.is_none())
                && !keys(&placed.shape).any(|key| corners.contains(&key))
        };
        let knives = Knives::new(faces.iter().filter(is_knife).map(|placed| placed.shape.points().to_vec()).collect());

        let mut removed = BTreeSet::new();
        let mut pieces = Vec::new();
        for (at, (line, shape)) in selected.iter().enumerate() {
            (input.progress)(at as f32 / selected.len() as f32);
            if let Some(cut) = knives.cut(shape) {
                pieces.extend(cut);
                removed.insert(*line);
            }
        }
        if self.colours {
            let faces = faces.iter().map(|placed| placed.shape.points().iter().map(|point| point.real()).collect());
            let faces: Vec<Vec<Vector>> = faces.collect();
            pieces.iter_mut().for_each(|piece| piece.colour = colour(piece, &faces));
        }
        pieces.sort_by_key(|piece| !piece.kind().is_face());
        let count = |kind| pieces.iter().filter(|piece| piece.kind() == kind).count();
        let counts = vec![
            Count::new(count(ShapeKind::Triangle), "triangle", "triangles"),
            Count::new(count(ShapeKind::Line), "line", "lines"),
            Count::new(count(ShapeKind::Conditional), "conditional line", "conditional lines"),
        ];
        let hide = self.alone.then(|| {
            let is_rest = |drawn| match drawn {
                Drawn::Shape(shape) => shape.kind().is_face(),
                Drawn::Reference(_) => true,
            };
            let rest = input.document.lines().filter(|line| Drawn::of(line.meaning()).is_some_and(is_rest));
            let rest = rest.map(|line| line.id()).filter(|line| !removed.contains(line));
            Hidden { lines: rest.chain(self.hidden.0.iter().copied()).collect(), ..Hidden::default() }
        });
        Ok(Output { hide, counts, ..Output::replacing(removed, input.place, &pieces) })
    }
}
