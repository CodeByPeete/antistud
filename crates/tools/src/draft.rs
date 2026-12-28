use std::collections::{BTreeMap, BTreeSet};

use ldraw::{Change, Edit, LineId, Place, Point, Shape, ShapeKind};
use mesh::VertexKey;

use crate::reshaped;
use crate::settings::choice;
use crate::sound::{rounded_point, sound};
use crate::tool::{Input, Refusal};

/// The number of a point. Points with the same [`VertexKey`] have the same one.
pub(crate) type Corner = usize;
/// The number of a shape. It is never used again for another one.
pub(crate) type ShapeId = usize;

choice! {
    /// What a tool changes that works on shapes of the part itself.
    pub enum Extent {
        /// All of them.
        Part = "part", "Whole part";
        /// Those that are selected.
        Selection = "selection", "Selection";
    }
}

impl Extent {
    /// The part's own surfaces it means.
    pub(crate) fn faces(self, draft: &Draft) -> Result<Vec<ShapeId>, Refusal> {
        match self {
            Self::Part => Ok(draft.own_faces()),
            Self::Selection => draft.selected_faces(),
        }
    }

    /// The points it means, by x, y and z.
    pub(crate) fn corners(self, draft: &Draft) -> Result<Vec<Corner>, Refusal> {
        match self {
            Self::Part => Ok(draft.corners().collect()),
            Self::Selection => draft.selected_corners(),
        }
    }
}

/// Where a shape comes from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    /// This line of the part.
    Line(LineId),
    /// A file the part uses. Nothing can change it.
    File,
    /// The tool, which puts it behind this line.
    Tool(LineId),
}

/// A shape while a tool works on its part.
pub(crate) struct Piece {
    /// Its line, for reading. Only the [`Draft`] changes it.
    pub shape: Shape,
    corners: [Corner; 4],
    source: Source,
    selected: bool,
    changed: bool,
    gone: bool,
}

impl Piece {
    /// The numbers of its points.
    pub fn corners(&self) -> &[Corner] {
        &self.corners[..self.shape.points().len()]
    }

    /// The points that belong to the shape itself, without the controls of a conditional line.
    pub fn ends(&self) -> &[Corner] {
        if self.shape.kind() == ShapeKind::Conditional { &self.corners[..2] } else { self.corners() }
    }

    /// The numbers of both ends of its edges, or of the line itself. Measuring lines have none.
    pub fn edges(&self) -> impl Iterator<Item = [Corner; 2]> + use<> {
        let (corners, count) = (self.corners, self.ends().len());
        let edges = match self.shape.kind() {
            ShapeKind::Triangle | ShapeKind::Quad => count,
            ShapeKind::Line | ShapeKind::Conditional => 1,
            _ => 0,
        };
        (0..edges).map(move |at| [corners[at], corners[(at + 1) % count]])
    }

    /// Whether it is a surface.
    pub fn is_face(&self) -> bool {
        self.shape.kind().is_face()
    }

    /// Whether it says something else than in the part the tool was given.
    pub fn is_changed(&self) -> bool {
        self.changed
    }

    /// Whether it was selected when the tool began, by itself or with the file it is in.
    pub fn is_selected(&self) -> bool {
        self.selected
    }

    /// Whether the part itself has it, so that it can change.
    pub fn is_own(&self) -> bool {
        self.source != Source::File
    }
}

/// A part while a tool works on it: all shapes, those of its files too, and which of them use a point. The tool changes
/// shapes and points here, and [`Draft::finish`] tells what that means for the lines of the part.
#[derive(Default)]
pub(crate) struct Draft {
    pieces: Vec<Piece>,
    numbers: BTreeMap<VertexKey, Corner>,
    points: Vec<Point>,
    uses: Vec<Vec<ShapeId>>,
    selected_points: Vec<Corner>,
    texts: Vec<(LineId, String)>,
}

impl Draft {
    /// The part a tool was given.
    pub fn new(input: &Input<'_>) -> Self {
        let mut draft = Self::default();
        for placed in input.flattened().shapes {
            let selected = input.selection.holds(&placed);
            let source = if placed.inside.is_some() { Source::File } else { Source::Line(placed.line) };
            draft.put(placed.shape, source, selected);
        }
        let points = input.selection.points.values();
        draft.selected_points = points.filter_map(|point| draft.corner(*point)).collect();
        draft
    }

    fn put(&mut self, shape: Shape, source: Source, selected: bool) -> ShapeId {
        let id = self.pieces.len();
        let corners = self.enter(id, &shape);
        self.pieces.push(Piece { shape, corners, source, selected, changed: false, gone: false });
        id
    }

    /// Notes that a shape uses its points.
    fn enter(&mut self, id: ShapeId, shape: &Shape) -> [Corner; 4] {
        let mut corners = [0; 4];
        for (corner, point) in corners.iter_mut().zip(shape.points()) {
            *corner = *self.numbers.entry(VertexKey::new(*point)).or_insert_with(|| {
                self.points.push(*point);
                self.uses.push(Vec::new());
                self.points.len() - 1
            });
            let uses = &mut self.uses[*corner];
            if uses.is_empty() {
                self.points[*corner] = *point;
            }
            if uses.last() != Some(&id) {
                uses.push(id);
            }
        }
        corners
    }

    /// Forgets that a shape uses its points.
    fn leave(&mut self, id: ShapeId) {
        for corner in self.pieces[id].corners().to_vec() {
            self.uses[corner].retain(|user| *user != id);
        }
    }

    /// A shape, if it still exists.
    pub fn get(&self, id: ShapeId) -> Option<&Piece> {
        self.pieces.get(id).filter(|piece| !piece.gone)
    }

    /// All shapes in the order of the lines, new ones last.
    pub fn pieces(&self) -> impl Iterator<Item = (ShapeId, &Piece)> {
        self.pieces.iter().enumerate().filter(|(_, piece)| !piece.gone)
    }

    /// The part's own shapes that are selected.
    pub fn selected(&self) -> Vec<ShapeId> {
        self.pieces().filter(|(_, piece)| piece.is_own() && piece.is_selected()).map(|(id, _)| id).collect()
    }

    /// The part's own surfaces.
    pub fn own_faces(&self) -> Vec<ShapeId> {
        self.pieces().filter(|(_, piece)| piece.is_own() && piece.is_face()).map(|(id, _)| id).collect()
    }

    /// The part's own surfaces that are selected, if there are any.
    pub fn selected_faces(&self) -> Result<Vec<ShapeId>, Refusal> {
        let mut faces = self.selected();
        faces.retain(|id| self.pieces[*id].is_face());
        if faces.is_empty() { Err(Refusal::NeedsSelection("surfaces".into())) } else { Ok(faces) }
    }

    /// The points that are selected by themselves.
    pub fn selected_points(&self) -> &[Corner] {
        &self.selected_points
    }

    /// The selected points and those of all selected shapes, by x, y and z, if there are any.
    pub fn selected_corners(&self) -> Result<Vec<Corner>, Refusal> {
        let shapes = self.pieces().filter(|(_, piece)| piece.is_selected()).flat_map(|(_, piece)| piece.corners());
        let corners = self.sorted(self.selected_points.iter().chain(shapes).copied());
        if corners.is_empty() { Err(Refusal::NeedsSelection("points".into())) } else { Ok(corners) }
    }

    /// Corners by x, y and z, each once.
    pub fn sorted(&self, corners: impl IntoIterator<Item = Corner>) -> Vec<Corner> {
        let by_key: BTreeMap<_, _> =
            corners.into_iter().map(|corner| (VertexKey::new(self.points[corner]), corner)).collect();
        by_key.into_values().collect()
    }

    /// All points that something uses, by x, y and z.
    pub fn corners(&self) -> impl Iterator<Item = Corner> {
        self.numbers.values().copied().filter(|corner| !self.uses[*corner].is_empty())
    }

    /// The number of a point that something uses.
    pub fn corner(&self, point: Point) -> Option<Corner> {
        self.numbers.get(&VertexKey::new(point)).copied().filter(|corner| !self.uses[*corner].is_empty())
    }

    /// Where a point is.
    pub fn point(&self, corner: Corner) -> Point {
        self.points[corner]
    }

    /// How many numbers for points there are.
    pub fn corner_count(&self) -> usize {
        self.points.len()
    }

    /// The shapes that use a point, each once.
    pub fn at(&self, corner: Corner) -> impl Iterator<Item = (ShapeId, &Piece)> {
        self.uses[corner].iter().map(|id| (*id, &self.pieces[*id]))
    }

    /// The surfaces at a point.
    pub fn faces_at(&self, corner: Corner) -> impl Iterator<Item = (ShapeId, &Piece)> {
        self.at(corner).filter(|(_, piece)| piece.is_face())
    }

    /// The surfaces that have both points as corners.
    pub fn faces_between(&self, [a, b]: [Corner; 2]) -> Vec<ShapeId> {
        self.faces_at(a).filter(|(_, piece)| piece.corners().contains(&b)).map(|(id, _)| id).collect()
    }

    /// The part's own lines of a kind with both ends there.
    pub fn lines_between(&self, [a, b]: [Corner; 2], kind: ShapeKind) -> Vec<ShapeId> {
        let is_there = |piece: &Piece| {
            piece.shape.kind() == kind && piece.is_own() && piece.ends().contains(&a) && piece.ends().contains(&b)
        };
        self.at(a).filter(|(_, piece)| a != b && is_there(piece)).map(|(id, _)| id).collect()
    }

    /// Puts new shapes behind the line of another one.
    pub fn add(&mut self, beside: ShapeId, shapes: impl IntoIterator<Item = Shape>) -> Vec<ShapeId> {
        let (Source::Line(line) | Source::Tool(line)) = self.pieces[beside].source else { return Vec::new() };
        shapes.into_iter().map(|shape| self.put(shape, Source::Tool(line), false)).collect()
    }

    /// Takes a shape away.
    pub fn remove(&mut self, id: ShapeId) {
        if self.get(id).is_some_and(Piece::is_own) {
            self.leave(id);
            self.pieces[id].gone = true;
        }
    }

    /// Puts other shapes in the place of one.
    pub fn swap(&mut self, id: ShapeId, shapes: impl IntoIterator<Item = Shape>) -> Vec<ShapeId> {
        let new = self.add(id, shapes);
        self.remove(id);
        new
    }

    /// Puts a line of text in the place of a shape.
    pub fn swap_for_text(&mut self, id: ShapeId, text: String) {
        if let Source::Line(line) | Source::Tool(line) = self.pieces[id].source {
            self.texts.push((line, text));
            self.remove(id);
        }
    }

    /// Changes a shape. It keeps its line.
    pub fn change(&mut self, id: ShapeId, shape: Shape) {
        if self.get(id).is_some_and(Piece::is_own) && self.pieces[id].shape != shape {
            self.leave(id);
            let corners = self.enter(id, &shape);
            let piece = &mut self.pieces[id];
            (piece.shape, piece.corners, piece.changed) = (shape, corners, true);
        }
    }

    /// Moves points at the same time in all shapes of the part itself, and tells which ones that are.
    pub fn move_corners(&mut self, moves: &BTreeMap<Corner, Point>) -> BTreeSet<ShapeId> {
        let users = moves.keys().flat_map(|corner| self.at(*corner)).filter(|(_, piece)| piece.is_own());
        let users: BTreeSet<_> = users.map(|(id, _)| id).collect();
        for id in &users {
            let piece = &self.pieces[*id];
            let mut shape = piece.shape.clone();
            for (point, corner) in shape.points_mut().iter_mut().zip(piece.corners()) {
                *point = moves.get(corner).copied().unwrap_or(*point);
            }
            self.change(*id, shape);
        }
        users
    }

    /// Rounds points in all shapes of the part itself, and gives where they are then.
    pub fn round_corners(&mut self, corners: impl IntoIterator<Item = Corner>, places: i32) -> Vec<Point> {
        let round = |corner: Corner| (corner, rounded_point(self.points[corner], places));
        let moves: BTreeMap<_, _> = corners.into_iter().map(round).collect();
        self.move_corners(&moves);
        moves.into_values().collect()
    }

    /// Removes those of the part's own shapes that have become a point or a line, and makes triangles of quads that
    /// have lost a corner. Tells how many shapes that were.
    pub fn clean(&mut self, ids: impl IntoIterator<Item = ShapeId>) -> usize {
        let mut cleaned = 0;
        for id in ids {
            let Some(piece) = self.get(id).filter(|piece| piece.is_own()) else { continue };
            match sound(piece.shape.clone()) {
                Some(shape) if shape == piece.shape => continue,
                Some(shape) => self.change(id, shape),
                None => self.remove(id),
            }
            cleaned += 1;
        }
        cleaned
    }

    /// Cleans the whole part.
    pub fn clean_all(&mut self) -> usize {
        self.clean(0..self.pieces.len())
    }

    /// The points around another one if the surfaces there close around it, by x, y and z.
    pub fn ring(&self, corner: Corner) -> Option<Vec<Corner>> {
        let (mut once, mut twice, mut faces) = (BTreeSet::new(), BTreeSet::new(), 0);
        for (_, face) in self.faces_at(corner) {
            twice.extend(face.corners().iter().filter(|other| !once.insert(**other)));
            faces += 1;
        }
        twice.remove(&corner);
        (twice.len() == faces).then(|| self.sorted(twice))
    }

    /// What has to change in the part.
    pub fn finish(self) -> Edit {
        let texts = self.texts.into_iter().map(|(line, text)| Change::Insert(Place::After(line), vec![text]));
        let shapes = self.pieces.into_iter().filter_map(|piece| match piece.source {
            Source::Line(line) if piece.gone => Some(Change::Remove(line)),
            Source::Line(line) if piece.changed => Some(reshaped(line, piece.shape, false)),
            Source::Tool(line) if !piece.gone => {
                Some(Change::Insert(Place::After(line), vec![piece.shape.to_string()]))
            }
            _ => None,
        });
        shapes.chain(texts).collect()
    }
}
