use std::collections::BTreeMap;

use ldraw::{Change, Edit, LineId, Place, Placed, Point, Shape, ShapeKind};
use mesh::VertexKey;

use crate::Selection;
use crate::settings::choice;
use crate::sound::rounded_point;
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
    pub(crate) fn faces(self, draft: &Draft, input: &Input<'_>) -> Result<Vec<ShapeId>, Refusal> {
        match self {
            Self::Part => Ok(draft.own_faces()),
            Self::Selection => draft.selected_faces(input.selection),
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
    /// The tool, which puts it behind this line or where new lines go.
    Tool(Option<LineId>),
}

/// A shape while a tool works on its part.
pub(crate) struct Piece {
    /// Its line, for reading. Only the [`Draft`] changes it.
    pub shape: Shape,
    corners: [Corner; 4],
    source: Source,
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

    /// Whether the part itself has it, so that it can change.
    pub fn is_own(&self) -> bool {
        self.source != Source::File
    }
}

/// A part while a tool works on it: all shapes, those of its files too, and which of them use a point. The tool changes
/// shapes and points here, and [`Draft::finish`] tells what that means for the lines of the part.
pub(crate) struct Draft {
    pieces: Vec<Piece>,
    numbers: BTreeMap<VertexKey, Corner>,
    points: Vec<Point>,
    uses: Vec<Vec<ShapeId>>,
    texts: Vec<(LineId, String)>,
}

impl Draft {
    /// The part a tool was given.
    pub fn new(input: &Input<'_>) -> Self {
        Self::of(input.flattened().shapes)
    }

    fn of(shapes: Vec<Placed>) -> Self {
        let (numbers, points, uses) = <_>::default();
        let mut draft = Self { pieces: Vec::with_capacity(shapes.len()), numbers, points, uses, texts: Vec::new() };
        for placed in shapes {
            draft.put(placed.shape, if placed.inside.is_some() { Source::File } else { Source::Line(placed.line) });
        }
        draft
    }

    fn put(&mut self, shape: Shape, source: Source) -> ShapeId {
        let id = self.pieces.len();
        let corners = self.enter(id, &shape);
        self.pieces.push(Piece { shape, corners, source, changed: false, gone: false });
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
    pub fn selected(&self, selection: &Selection) -> Vec<ShapeId> {
        let is_selected = |piece: &Piece| matches!(piece.source, Source::Line(line) if selection.lines.contains(&line));
        self.pieces().filter(|(_, piece)| is_selected(piece)).map(|(id, _)| id).collect()
    }

    /// The part's own surfaces.
    pub fn own_faces(&self) -> Vec<ShapeId> {
        self.pieces().filter(|(_, piece)| piece.is_own() && piece.is_face()).map(|(id, _)| id).collect()
    }

    /// The part's own surfaces that are selected, if there are any.
    pub fn selected_faces(&self, selection: &Selection) -> Result<Vec<ShapeId>, Refusal> {
        let mut faces = self.selected(selection);
        faces.retain(|id| self.pieces[*id].is_face());
        if faces.is_empty() { Err(Refusal::NeedsSelection("surfaces".into())) } else { Ok(faces) }
    }

    /// The selected points and those of all selected shapes, by x, y and z.
    pub fn selected_corners(&self, selection: &Selection) -> Vec<Corner> {
        let shapes = self.selected(selection).into_iter().flat_map(|id| self.pieces[id].corners().to_vec());
        let points = selection.points.values().filter_map(|point| self.corner(*point));
        self.sorted(points.chain(shapes))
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
        let line = match self.pieces[beside].source {
            Source::Line(line) => Some(line),
            Source::Tool(line) => line,
            Source::File => return Vec::new(),
        };
        shapes.into_iter().map(|shape| self.put(shape, Source::Tool(line))).collect()
    }

    /// Puts a new shape where new lines go.
    pub fn append(&mut self, shape: Shape) -> ShapeId {
        self.put(shape, Source::Tool(None))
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
        if let Source::Line(line) | Source::Tool(Some(line)) = self.pieces[id].source {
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

    /// Moves a point in all shapes of the part itself and tells which ones that are.
    pub fn move_corner(&mut self, corner: Corner, to: Point) -> Vec<ShapeId> {
        let users: Vec<_> = self.at(corner).filter(|(_, piece)| piece.is_own()).map(|(id, _)| id).collect();
        for id in &users {
            let piece = &self.pieces[*id];
            let mut shape = piece.shape.clone();
            for (point, number) in shape.points_mut().iter_mut().zip(piece.corners()) {
                if *number == corner {
                    *point = to;
                }
            }
            self.change(*id, shape);
        }
        users
    }

    /// Rounds a point in all shapes of the part itself. Gives the number it has then.
    pub fn round_corner(&mut self, corner: Corner, places: i32) -> Option<Corner> {
        let to = rounded_point(self.points[corner], places);
        self.move_corner(corner, to);
        self.corner(to)
    }

    /// What has to change in the part.
    pub fn finish(self, input: &Input<'_>) -> Edit {
        let texts = self.texts.into_iter().map(|(line, text)| Change::Insert(Place::After(line), vec![text]));
        let shapes = self.pieces.into_iter().filter_map(|piece| match piece.source {
            Source::Line(line) if piece.gone => Some(Change::Remove(line)),
            Source::Line(line) if piece.changed => Some(Change::Replace(line, piece.shape.to_string())),
            Source::Tool(line) if !piece.gone => {
                Some(Change::Insert(line.map_or(input.place, Place::After), vec![piece.shape.to_string()]))
            }
            _ => None,
        });
        shapes.chain(texts).collect()
    }
}
