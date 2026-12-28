use std::collections::{BTreeMap, BTreeSet, HashSet};

use decimal::Decimal;
use ldraw::{Point, Shape, ShapeKind};
use mesh::{Near, Vector, VertexKey, nearest_on_segment, nearest_on_triangle, ray_on_triangle};

use crate::divide::{Cut, pair, split_edges};
use crate::draft::{Corner, Draft, Piece, ShapeId};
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
pub(crate) struct Edges {
    near: Near<[Corner; 2]>,
    known: HashSet<[Corner; 2]>,
}

impl Edges {
    /// All edges of a part.
    pub fn new(draft: &Draft) -> Self {
        let mut edges = Self { near: Near::new::<[Vector; 2]>([]), known: HashSet::new() };
        edges.add(draft, draft.pieces().map(|(_, piece)| piece));
        edges
    }

    /// Gets to know shapes that have changed.
    fn add<'a>(&mut self, draft: &Draft, pieces: impl Iterator<Item = &'a Piece>) {
        let edges = pieces.flat_map(Piece::edges).map(|[a, b]| pair(a, b));
        let new: Vec<_> = edges.filter(|edge| self.known.insert(*edge)).collect();
        self.near.extend(new.into_iter().map(|edge| (edge.map(|corner| draft.point(corner).real()), edge)));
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
        let mut best: Option<(f64, (ShapeKind, ShapeId), [Corner; 2])> = None;
        self.near.search(real, reach, |edge| {
            let far = best.map_or(reach, |(distance, ..)| distance);
            let place = nearest_on_segment(real, edge.map(|corner| draft.point(corner).real()));
            // Smaller differences come from calculating.
            let distance = ((place - real).length() / SAME).round() * SAME;
            if distance < reach && distance <= far {
                let has_edge = |piece: &Piece| piece.edges().any(|[a, b]| pair(a, b) == *edge);
                let users = draft.at(edge[0]).filter(|(id, piece)| has_edge(piece) && !is_left_out(*id, piece));
                // Of edges in the same distance, that of the first line counts, then of the first triangle and so on.
                if let Some(first) = users.map(|(id, piece)| (piece.shape.kind(), id)).min()
                    && best.is_none_or(|(_, of, _)| distance < far || first < of)
                {
                    best = Some((distance, first, *edge));
                }
            }
            best.map_or(reach, |(distance, ..)| distance + SAME)
        });
        let edge = best?.2;
        let place = nearest_on_segment(to, edge.map(|corner| draft.point(corner)));
        // A point that is there already keeps its numbers.
        Some((edge, if VertexKey::new(place) == VertexKey::new(to) { to } else { tidied(place) }))
    }

    /// Moves a point to a place on an edge, and gives everything with this edge a corner there.
    pub fn attach(&mut self, draft: &mut Draft, corner: Corner, edge: [Corner; 2], place: Point) {
        let is_end = edge.iter().any(|end| VertexKey::new(draft.point(*end)) == VertexKey::new(place));
        if !is_end {
            unfold(draft, corner, edge);
        }
        let mut changed = draft.move_corners(&[(corner, place)].into());
        if !is_end {
            split_edges(draft, &[edge].into(), &Cut::At(place));
        }
        changed.extend(draft.corner(place).into_iter().flat_map(|corner| draft.at(corner)).map(|(id, _)| id));
        draft.clean(changed.iter().copied());
        self.add(draft, changed.iter().filter_map(|id| draft.get(*id)));
    }
}

/// Prepares surfaces for a corner that comes to lie on another side of theirs. The part between both would lie on
/// itself: nothing is left of a triangle, and a quad loses its corner between them.
fn unfold(draft: &mut Draft, corner: Corner, edge: [Corner; 2]) {
    let has_edge = |piece: &Piece| piece.is_face() && edge.iter().all(|end| piece.corners().contains(end));
    let folded: Vec<_> = draft.at(corner).filter(|(_, piece)| has_edge(piece)).map(|(id, _)| id).collect();
    for id in folded {
        let Some(piece) = draft.get(id) else { continue };
        let corners = piece.corners();
        let across =
            corners.iter().position(|own| *own == corner).map_or(corner, |at| corners[(at + 2) % corners.len()]);
        let kept = corners
            .iter()
            .zip(piece.shape.points())
            .filter(|(own, _)| **own == corner || **own == across || !edge.contains(own));
        let kept: Vec<_> = kept.map(|(_, point)| *point).collect();
        match Shape::new(ShapeKind::Triangle, piece.shape.colour, &kept).filter(|_| corners.len() == 4) {
            Some(triangle) => draft.change(id, triangle),
            None => draft.remove(id),
        }
    }
}

/// Where each of the points goes.
struct Joining<'a> {
    settings: &'a JoinPoints,
    points: Vec<Corner>,
    /// All shapes with one of the points. None of them can be where another one goes.
    own: BTreeSet<ShapeId>,
}

impl Joining<'_> {
    fn moves(&self, draft: &mut Draft) -> BTreeMap<Corner, Point> {
        let points = self.points.iter().copied();
        match self.settings.to {
            Target::Middle => {
                let middle = Vector::mean(points.clone().map(|corner| draft.point(corner))).unwrap_or_default();
                points.map(|corner| (corner, tidied(middle))).collect()
            }
            Target::Place => points.map(|corner| (corner, self.settings.place)).collect(),
            Target::Point => {
                let is_end = |corner: &Corner| draft.at(*corner).any(|(_, piece)| piece.ends().contains(corner));
                let ends = draft.corners().filter(|corner| !self.points.contains(corner)).filter(is_end);
                let others: Vec<_> = ends.map(|corner| draft.point(corner)).collect();
                let nearest = |from: Point| {
                    let far = |to: &&Point| (to.drawn() - from.drawn()).length();
                    others.iter().min_by(|a, b| far(a).total_cmp(&far(b)))
                };
                points.filter_map(|corner| Some((corner, *nearest(draft.point(corner))?))).collect()
            }
            Target::Edge => {
                let mut edges = Edges::new(draft);
                let is_own = |id, _: &Piece| self.own.contains(&id);
                let mut moves = BTreeMap::new();
                for corner in points {
                    let found = edges.nearest(draft, draft.point(corner), f64::INFINITY, is_own);
                    let Some((edge, place)) = found else { continue };
                    if self.settings.split {
                        edges.attach(draft, corner, edge, place);
                    }
                    moves.insert(corner, place);
                }
                moves
            }
            Target::Face | Target::Ahead => {
                let halves = draft.pieces().filter(|(id, piece)| piece.is_face() && !self.own.contains(id));
                let halves: Vec<_> = halves.flat_map(|(_, piece)| halves_of(piece.shape.points())).collect();
                let target = |from| match self.settings.to {
                    Target::Face => nearest_face(from, &halves),
                    _ => face_ahead(from, self.settings.direction, &halves),
                };
                points.filter_map(|corner| Some((corner, target(draft.point(corner))?))).collect()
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

fn nearest_face(from: Point, triangles: &[[Point; 3]]) -> Option<Point> {
    let real = from.real();
    let far = |corners: &[Point; 3]| (nearest_on_triangle(real, corners.map(Vector::real)) - real).length();
    let measured = triangles.iter().map(|corners| (far(corners), corners));
    let (_, nearest) = measured.min_by(|(a, _), (b, _)| a.total_cmp(b))?;
    Some(tidied(nearest_on_triangle(from, *nearest)))
}

fn face_ahead(from: Point, direction: Point, triangles: &[[Point; 3]]) -> Option<Point> {
    let ways = triangles.iter().filter_map(|corners| ray_on_triangle(from, direction, *corners));
    let nearest = ways.min_by(|a, b| a.cmp(b)).filter(|way| *way > Decimal::ZERO)?;
    Some(tidied(from + direction * nearest))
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
        let points = draft.selected_corners()?;
        let own = points.iter().flat_map(|corner| draft.at(*corner)).map(|(id, _)| id).collect();
        let moves = Joining { settings: self, points, own }.moves(&mut draft);
        if moves.is_empty() {
            return Err(Refusal::Impossible("There is nothing that the points could be moved to".into()));
        }
        draft.move_corners(&moves);
        draft.clean_all();
        let counts = vec![Count::new(moves.len(), "point moved", "points moved")];
        Ok(Output { edit: draft.finish(), select: Select::These(<_>::default()), counts, ..Output::default() })
    }
}
