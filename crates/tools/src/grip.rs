use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use decimal::{Decimal, Tidy};
use ldraw::{Change, Document, Edit, FileKey, Library, LineId, Meaning, Point, Reference, Shape, flatten_lines};
use mesh::{Matrix, Placement, VertexKey};

use crate::sound::sound;
use crate::{Selection, keyed};

/// What moves when something is moved, turned or stretched. Made once, it answers for every new place at once, as
/// dragging needs it.
#[derive(Clone, Debug)]
pub struct Grip {
    /// Every different point that moves. Thousands of shapes share them, so each one is calculated only once.
    points: Vec<Point>,
    /// Which of the points in [`Grip::points`] are selected themselves.
    selected: Vec<usize>,
    shapes: Vec<Held>,
    references: Vec<(LineId, Reference)>,
}

/// A line with a shape that moves, at least with one of its points.
#[derive(Clone, Debug)]
struct Held {
    line: LineId,
    /// As it was put the last time. Moving writes all its corners that move anew, and into the same memory if nobody
    /// uses the last place anymore.
    shape: Arc<Shape>,
    /// Whether it is a `0 !:` line.
    is_textured: bool,
    /// Which of the points in [`Grip::points`] each corner is, if it moves.
    corners: [Option<usize>; 4],
}

impl Grip {
    /// Takes hold of what is selected: its lines, and the lines whose points are all selected. `tidy` tells how
    /// thoroughly traces of rounding are removed from coordinates before they move.
    pub fn new(document: &Document, selection: &Selection, tidy: Tidy) -> Self {
        Self::holding(document, selection, tidy, |shape| [selection.has_points(shape.points()); 4])
    }

    /// Takes hold of what is selected and of every point in it, wherever else that is used. The points of selected
    /// files count too, which is why it needs to know where the part is and what it can use.
    pub fn with_neighbours(
        document: &Document,
        file: Option<&FileKey>,
        library: &Library,
        selection: &Selection,
        tidy: Tidy,
    ) -> Self {
        let mut held: HashSet<VertexKey> = selection.points.keys().copied().collect();
        let has_files = selection.lines.iter().filter_map(|id| document.line(*id));
        if has_files.into_iter().any(|line| matches!(line.meaning(), Meaning::Reference(_))) {
            let flattened = flatten_lines(document, file, library, &|id| selection.lines.contains(&id));
            let inner = flattened.shapes.iter().filter(|placed| placed.inside.is_some());
            held.extend(inner.flat_map(|placed| placed.shape.points()).map(|point| VertexKey::new(*point)));
        }
        for line in selection.lines.iter().filter_map(|id| document.line(*id)) {
            if let Some((shape, _)) = drawn(line.meaning()) {
                held.extend(shape.ends().iter().map(|point| VertexKey::new(*point)));
            }
        }
        Self::holding(document, selection, tidy, |shape| {
            let mut moves = [false; 4];
            for (point, moves) in shape.points().iter().zip(&mut moves) {
                *moves = held.contains(&VertexKey::new(*point));
            }
            moves
        })
    }

    /// Takes hold of the selected lines, and of the points that `along` picks in all others.
    fn holding(document: &Document, selection: &Selection, tidy: Tidy, along: impl Fn(&Shape) -> [bool; 4]) -> Self {
        let mut grip = Self { points: Vec::new(), selected: Vec::new(), shapes: Vec::new(), references: Vec::new() };
        let mut places: HashMap<Point, usize> = HashMap::new();
        let mut place = |point: &Point| {
            *places.entry(*point).or_insert_with(|| {
                grip.points.push(point.map(|value| value.tidy(tidy)));
                grip.points.len() - 1
            })
        };
        for line in document.lines() {
            let is_selected = selection.lines.contains(&line.id());
            if let Some((shape, is_textured)) = drawn(line.meaning()) {
                let moves = if is_selected { [true; 4] } else { along(shape) };
                let mut corners = [None; 4];
                for ((point, corner), _) in shape.points().iter().zip(&mut corners).zip(moves).filter(|(_, m)| *m) {
                    *corner = Some(place(point));
                }
                if corners != [None; 4] {
                    grip.shapes.push(Held { line: line.id(), shape: shape.clone(), is_textured, corners });
                }
            } else if let (Meaning::Reference(reference), true) = (line.meaning(), is_selected) {
                grip.references.push((line.id(), (**reference).clone()));
            }
        }
        grip.selected = selection.points.values().map(place).collect();
        grip
    }

    /// All shapes that move, at least with one of their points: their lines, and for each point the number that it has
    /// in this grip if it moves.
    pub fn shapes(&self) -> impl Iterator<Item = (LineId, &Shape, &[Option<usize>])> {
        self.shapes.iter().map(|held| (held.line, &*held.shape, &held.corners[..held.shape.points().len()]))
    }

    /// The lines of all files that move.
    pub fn references(&self) -> impl Iterator<Item = LineId> {
        self.references.iter().map(|(line, _)| *line)
    }

    /// Whether nothing would move.
    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty() && self.references.is_empty()
    }

    /// The Edit that puts everything somewhere else, starting from where it was when the grip was made. Surfaces that
    /// are mirrored as a whole keep their front.
    pub fn moved(&mut self, by: &Placement<Decimal>) -> Edit {
        self.moved_with_points(by, by.matrix).0
    }

    /// Like [`Grip::moved`], together with where the selected points are then. Files are turned and stretched by a
    /// matrix of their own, as they must not become flat.
    pub fn moved_with_points(
        &mut self,
        by: &Placement<Decimal>,
        files: Matrix<Decimal>,
    ) -> (Edit, BTreeMap<VertexKey, Point>) {
        let points = moved(by, &self.points);
        let flattens = by.matrix.determinant().is_zero();
        let edit = self.placed(&points, files.determinant().is_negative(), flattens, |old| Placement {
            matrix: files * old.matrix,
            offset: *by * old.offset,
        });
        (edit, keyed(self.selected.iter().map(|at| points[*at])))
    }

    /// The Edit that changes every point that is held with one function and every reference with another.
    pub fn changed(
        &mut self,
        point: impl Fn(Point) -> Point,
        placement: impl Fn(Placement<Decimal>) -> Placement<Decimal>,
    ) -> Edit {
        let points: Vec<_> = self.points.iter().map(|old| point(*old)).collect();
        self.placed(&points, false, true, placement)
    }

    /// The Edit that gives every point its new place. Shapes that become a point or a line go away; shapes that move
    /// as a whole can only do so if something `flattens` them.
    fn placed(
        &mut self,
        points: &[Point],
        mirrors: bool,
        flattens: bool,
        placement: impl Fn(Placement<Decimal>) -> Placement<Decimal>,
    ) -> Edit {
        let shapes = self.shapes.iter_mut().map(|held| {
            let new = Arc::make_mut(&mut held.shape);
            for (point, corner) in new.points_mut().iter_mut().zip(held.corners) {
                *point = corner.map_or(*point, |at| points[at]);
            }
            let is_whole = held.corners[..new.points().len()].iter().all(Option::is_some);
            if mirrors && is_whole {
                new.flip();
            }
            let (shape, stays) = (held.shape.clone(), is_whole && !flattens);
            match if stays { Some(shape) } else { sound(Arc::unwrap_or_clone(shape)).map(Arc::new) } {
                None => Change::Remove(held.line),
                Some(shape) => reshaped(held.line, shape, held.is_textured),
            }
        });
        let references = self.references.iter().map(|(line, reference)| {
            let reference = Reference { placement: placement(reference.placement), ..reference.clone() };
            Change::Replace(*line, reference.to_string())
        });
        shapes.chain(references).collect()
    }
}

/// `by * point` for many points. Terms that change nothing are left out, which in most movements are nearly all of them.
fn moved(by: &Placement<Decimal>, points: &[Point]) -> Vec<Point> {
    // Far finer than any file, but products still fit into the numbers a processor is quick with.
    const PLACES: i32 = 26;
    let shorter = |value: Decimal| if value.scale() > PLACES { value.round_places(PLACES) } else { value };
    let factors =
        by.matrix.map(shorter).0.map(|row| row.0.map(|factor| (!factor.is_zero(), factor == Decimal::ONE, factor)));
    let moved = |point: &Point| {
        let mut result = by.offset;
        for (row, sum) in factors.iter().zip(&mut result.0) {
            for ((_, is_one, factor), value) in row.iter().zip(point.0).filter(|((counts, ..), _)| *counts) {
                *sum = *sum + if *is_one { value } else { *factor * value };
            }
        }
        result
    };
    points.iter().map(moved).collect()
}

/// The change that gives a line another shape. `is_textured` tells whether it is a `0 !:` line, see [`drawn`].
pub fn reshaped(line: LineId, shape: impl Into<Arc<Shape>>, is_textured: bool) -> Change {
    let shape = shape.into();
    if is_textured { Change::Replace(line, format!("0 !: {shape}")) } else { Change::Reshape(line, shape) }
}

/// The shape of a line, and whether it is a `0 !:` line: one only for programs that show pictures on surfaces.
pub fn drawn(meaning: &Meaning) -> Option<(&Arc<Shape>, bool)> {
    match meaning {
        Meaning::Shape(shape) => Some((shape, false)),
        Meaning::Textured(inner) => drawn(inner).map(|(shape, _)| (shape, true)),
        _ => None,
    }
}
