use std::collections::{BTreeMap, BTreeSet, HashSet};

use decimal::Decimal;
use ldraw::Point;
use mesh::{Near, Vector, VertexKey, nearest_on_segment, nearest_on_triangle, ray_on_triangle};

use crate::divide::{Cut, cut_edges};
use crate::draft::{Corner, Draft, Extent, Piece, ShapeId};
use crate::rectangles::join_triangles;
use crate::settings::{Kind, Meant, Start, choice, settings};
use crate::sound::tidied;
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};

choice! {
    /// Where points go.
    pub enum Target {
        /// All to the middle between them.
        Middle = "middle", "Their middle";
        /// All to one place.
        Place = "place", "One of them";
        /// Each to the nearest other point.
        Point = "point", "Nearest point";
        /// Each to the nearest edge.
        Edge = "edge", "Nearest edge";
        /// Each to the nearest surface.
        Face = "face", "Nearest surface";
        /// Each in one direction, to the first surface there.
        Ahead = "ahead", "Surface in a direction";
    }
}

settings! {
    /// Moves points onto each other or onto something else, with everything that uses them.
    pub struct JoinPoints {
        /// Where they go.
        to: Target = Target::Middle, "Move to", Target::KIND, "";
        /// The place for all.
        place: Point = Point::ZERO, "Point", Kind::Point(Meant::Place), "", when "to" = ["place"], start Start::LastPoint;
        /// The way to the surface.
        direction: Point = Point::ZERO, "Direction", Kind::Point(Meant::Direction),
            "Points without a surface ahead stay where they are.", when "to" = ["ahead"];
        /// Whether the edge gets a corner there.
        split: bool = false, "Split the edge", Kind::Switch,
            "Everything with this edge gets a corner at the point.", when "to" = ["edge"];
    }
}

/// Distances that differ by less count as the same.
const SAME: f64 = 1e-9;

/// Finds edges near a point while the part changes.
pub(crate) struct Edges(Near<[Corner; 2]>);

impl Edges {
    /// All edges of a part, but for those that only shapes have which are left out.
    pub fn new(draft: &Draft, is_left_out: impl Fn(ShapeId) -> bool) -> Self {
        let mut edges = Self(Near::default());
        edges.add(draft, draft.pieces().filter(|(id, _)| !is_left_out(*id)).map(|(_, piece)| piece));
        edges
    }

    /// Gets to know new shapes and those that have changed.
    fn add<'a>(&mut self, draft: &Draft, pieces: impl Iterator<Item = &'a Piece>) {
        let edges: BTreeSet<_> = pieces.flat_map(Piece::edges).collect();
        self.0.extend(edges.into_iter().map(|edge| (edge.map(|corner| draft.point(corner).real()), edge)));
    }

    /// The nearest edge that is less than `reach` away, and where on it. Edges that only shapes have which are left out
    /// don't count.
    pub fn nearest(
        &self,
        draft: &Draft,
        to: Point,
        reach: f64,
        is_left_out: impl Fn(ShapeId, &Piece) -> bool,
    ) -> Option<([Corner; 2], Point)> {
        let real = to.real();
        let (_, edge) = self.0.nearest(real, reach, |edge| {
            let place = nearest_on_segment(real, edge.map(|corner| draft.point(corner).real()));
            let has_edge = |piece: &Piece| piece.edges().any(|own| own == *edge);
            let users = draft.between(*edge).filter(|(id, piece)| has_edge(piece) && !is_left_out(*id, piece));
            // Of edges in the same distance, that of the first line counts, then of the first triangle and so on.
            let first = users.map(|(id, piece)| (piece.shape.kind(), id)).min()?;
            // Smaller differences come from calculating.
            Some((((place - real).length() / SAME).round() * SAME, (first, *edge)))
        })?;
        let place = nearest_on_segment(to, edge.map(|corner| draft.point(corner)));
        // A point that is there already keeps its numbers.
        Some((edge, if VertexKey::new(place) == VertexKey::new(to) { to } else { tidied(place) }))
    }

    /// Moves a point to a place on an edge, and gives everything with this edge a corner there.
    pub fn attach(&mut self, draft: &mut Draft, corner: Corner, edge: [Corner; 2], place: Point) {
        let is_end = edge.iter().any(|end| VertexKey::new(draft.point(*end)) == VertexKey::new(place));
        let mut changed = draft.move_corners(&[(corner, place)].into());
        let first = draft.next();
        if !is_end {
            cut_edges(draft, &[edge].into(), &Cut::At(place));
            join_triangles(draft, first);
        }
        changed.extend(first..draft.next());
        draft.clean(changed.iter().copied());
        self.add(draft, changed.iter().filter_map(|id| draft.get(*id)));
    }
}

impl JoinPoints {
    /// Where each of the points goes. No shape with one of them can be where another one goes.
    fn moves(&self, draft: &mut Draft, points: Vec<Corner>) -> BTreeMap<Corner, Point> {
        let own: HashSet<_> = points.iter().flat_map(|corner| draft.at(*corner)).map(|(id, _)| id).collect();
        match self.to {
            Target::Middle => {
                let middle = Vector::mean(points.iter().map(|corner| draft.point(*corner))).unwrap_or_default();
                points.into_iter().map(|corner| (corner, tidied(middle))).collect()
            }
            Target::Place => points.into_iter().map(|corner| (corner, self.place)).collect(),
            Target::Point => {
                let chosen: HashSet<_> = points.iter().copied().collect();
                let is_end = |corner: &Corner| draft.at(*corner).any(|(_, piece)| piece.ends().contains(corner));
                let ends = draft.corners().filter(|corner| !chosen.contains(corner)).filter(is_end);
                // The original looks for them in 32-bit floats.
                let real = |corner: Corner| draft.point(corner).drawn().real();
                let mut others = Near::default();
                others.extend(ends.enumerate().map(|(place, corner)| ([real(corner)], (place, corner))));
                let nearest = |from: Corner| {
                    let far = |to: Corner| (draft.point(to).drawn() - draft.point(from).drawn()).length();
                    others.nearest(real(from), f64::INFINITY, |to| Some((far(to.1).into(), *to)))
                };
                points.into_iter().filter_map(|corner| Some((corner, draft.point(nearest(corner)?.1)))).collect()
            }
            Target::Edge => {
                let mut edges = Edges::new(draft, |id| own.contains(&id));
                let nearest = |edges: &Edges, draft: &Draft, to: Point| {
                    edges.nearest(draft, to, f64::INFINITY, |id, _| own.contains(&id))
                };
                let target = |corner| Some((corner, nearest(&edges, draft, draft.point(corner))?.1));
                let moves: BTreeMap<_, _> = points.into_iter().filter_map(target).collect();
                for (corner, place) in moves.iter().filter(|_| self.split) {
                    // The points before may have cut the edge there already.
                    if let Some((edge, _)) = nearest(&edges, draft, *place) {
                        edges.attach(draft, *corner, edge, *place);
                    }
                }
                moves
            }
            Target::Face | Target::Ahead => {
                let faces = draft.pieces().filter(|(id, piece)| piece.is_face() && !own.contains(id));
                let halves: Vec<_> = faces.flat_map(|(_, piece)| halves_of(piece.shape.points())).collect();
                let mut near = Near::default();
                near.extend(halves.iter().enumerate().map(|(place, half)| (half.map(Vector::real), place)));
                let nearest = |from: Point| {
                    let real = from.real();
                    let far = |half: [Point; 3]| (nearest_on_triangle(real, half.map(Vector::real)) - real).length();
                    let half = near.nearest(real, f64::INFINITY, |place| Some((far(halves[*place]), *place)))?;
                    Some(nearest_on_triangle(from, halves[half]))
                };
                let ahead = |from: Point| {
                    let ways = halves.iter().filter_map(|half| ray_on_triangle(from, self.direction, *half));
                    let way = ways.min_by(Decimal::cmp).filter(|way| *way > Decimal::ZERO)?;
                    Some(from + self.direction * way)
                };
                let target = |from| if self.to == Target::Face { nearest(from) } else { ahead(from) };
                points.into_iter().filter_map(|corner| Some((corner, tidied(target(draft.point(corner))?)))).collect()
            }
        }
    }
}

/// The triangles of a surface.
fn halves_of(corners: &[Point]) -> Vec<[Point; 3]> {
    match *corners {
        [a, b, c] => vec![[a, b, c]],
        [a, b, c, d] => vec![[a, b, c], [c, d, a]],
        _ => Vec::new(),
    }
}

impl Operation for JoinPoints {
    const ID: &'static str = "join-points";
    const TITLE: &'static str = "Join points";
    const SECTION: Section = Section::Clean;
    const FORMERLY: &'static [&'static str] = &[
        "Merge to average",
        "Merge to last selected",
        "Merge to nearest vertex",
        "Merge to nearest edge",
        "Merge to nearest face",
    ];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let points = Extent::Selection.corners(&draft)?;
        let moves = self.moves(&mut draft, points);
        if moves.is_empty() {
            return Err(Refusal::Impossible("There is nothing that the points could be moved to".into()));
        }
        draft.move_corners(&moves);
        draft.clean_all();
        let counts = vec![Count::new(moves.len(), "point moved", "points moved")];
        Ok(Output { edit: draft.finish(), select: Select::These(<_>::default()), counts, ..Output::default() })
    }
}
