use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use decimal::{Decimal, Tidy};
use ldraw::{
    Change, Document, Edit, FileKey, Library, Line, LineId, Meaning, Point, Reference, Shape, ShapeKind, Solid,
    flatten_lines,
};
use mesh::{Matrix, Placement, VertexKey};

use crate::sound::sound;
use crate::{Selection, keyed};

/// What moves when something is moved, turned or stretched. Made once, it answers for every new place at once, as
/// dragging needs it.
#[derive(Clone, Debug)]
pub struct Grip {
    /// Every different point that moves. Thousands of shapes share them, so each one is calculated only once.
    points: Vec<Point>,
    /// The selected points.
    selected: Vec<Point>,
    shapes: Vec<Held>,
    wholes: Vec<Whole>,
}

/// A line that puts something as a whole somewhere, so that only its placement can change.
#[derive(Clone, Debug)]
pub(crate) struct Whole {
    line: LineId,
    /// Where it is.
    pub placement: Placement<Decimal>,
    what: Put,
}

#[derive(Clone, Debug)]
enum Put {
    File(Reference),
    Body(Solid),
}

impl Whole {
    fn new(line: &Line) -> Option<Self> {
        let (placement, what) = match line.meaning() {
            Meaning::Reference(reference) => (reference.placement, Put::File((**reference).clone())),
            Meaning::Solid(solid) => {
                let mut solid = (**solid).clone();
                (*solid.placement_mut()?, Put::Body(solid))
            }
            _ => return None,
        };
        Some(Self { line: line.id(), placement, what })
    }

    /// The name of the file, unless it is a solid body.
    pub fn file(&self) -> Option<&str> {
        match &self.what {
            Put::File(reference) => Some(&reference.name),
            Put::Body(_) => None,
        }
    }

    /// The change that puts it somewhere else.
    fn at(&self, placement: Placement<Decimal>) -> Change {
        let text = match self.what.clone() {
            Put::File(reference) => Reference { placement, ..reference }.to_string(),
            Put::Body(mut solid) => {
                solid.placement_mut().into_iter().for_each(|own| *own = placement);
                solid.to_string()
            }
        };
        Change::Replace(self.line, text)
    }
}

/// A line with a shape that moves, at least with one of its points.
#[derive(Clone, Debug)]
struct Held {
    line: LineId,
    shape: Shape,
    /// Whether it is a `0 !:` line.
    is_textured: bool,
    /// Which of the points in [`Grip::points`] each corner is, if it moves.
    corners: [Option<usize>; 4],
}

impl Grip {
    /// Takes hold of what is selected: its lines, and the lines whose points are all selected. `tidy` tells how
    /// thoroughly traces of rounding are removed from coordinates before they move.
    pub fn new(document: &Document, selection: &Selection, tidy: Tidy) -> Self {
        Self::holding(document, selection, tidy, |shape| {
            let is_held = shape.points().iter().all(|point| selection.points.contains_key(&VertexKey::new(*point)));
            [is_held; 4]
        })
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
                held.extend(ends(shape).iter().map(|point| VertexKey::new(*point)));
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
        let tidied = |point: Point| point.map(|value| value.tidy(tidy));
        let selected = selection.points.values().copied().map(tidied).collect();
        let mut grip = Self { points: Vec::new(), selected, shapes: Vec::new(), wholes: Vec::new() };
        let mut places: HashMap<Point, usize> = HashMap::new();
        for line in document.lines() {
            let is_selected = selection.lines.contains(&line.id());
            if let Some((shape, is_textured)) = drawn(line.meaning()) {
                let moves = if is_selected { [true; 4] } else { along(shape) };
                let mut corners = [None; 4];
                for ((point, corner), _) in shape.points().iter().zip(&mut corners).zip(moves).filter(|(_, m)| *m) {
                    *corner = Some(*places.entry(*point).or_insert_with(|| {
                        grip.points.push(tidied(*point));
                        grip.points.len() - 1
                    }));
                }
                if corners != [None; 4] {
                    grip.shapes.push(Held { line: line.id(), shape: shape.clone(), is_textured, corners });
                }
            } else if is_selected {
                grip.wholes.extend(Whole::new(line));
            }
        }
        grip
    }

    /// The lines of all shapes that move, at least with one of their points.
    pub fn shapes(&self) -> impl Iterator<Item = LineId> {
        self.shapes.iter().map(|held| held.line)
    }

    /// Whether nothing would move.
    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty() && self.wholes.is_empty()
    }

    /// The names of the files that move.
    pub(crate) fn files(&self) -> impl Iterator<Item = &str> {
        self.wholes.iter().filter_map(Whole::file)
    }

    /// The Edit that puts everything somewhere else, starting from where it was when the grip was made. Surfaces that
    /// are mirrored as a whole keep their front.
    pub fn moved(&self, by: &Placement<Decimal>) -> Edit {
        self.flattened(by, by.matrix.determinant().is_negative(), |old| by.matrix * old.placement.matrix)
    }

    /// Like [`Grip::moved`], but files and solid bodies are turned and stretched in another way, as they must not
    /// become flat, and it is said whether it `mirrors`, which something flat can't tell.
    pub(crate) fn flattened(
        &self,
        by: &Placement<Decimal>,
        mirrors: bool,
        wholes: impl Fn(&Whole) -> Matrix<Decimal>,
    ) -> Edit {
        let flattens = by.matrix.determinant().is_zero();
        self.put(&put(by, &self.points), mirrors, flattens, |old| Placement {
            matrix: wholes(old),
            offset: *by * old.placement.offset,
        })
    }

    /// The Edit that changes every point that is held with one function, and the place of every file and solid body with
    /// another.
    pub(crate) fn changed(
        &self,
        mirrors: bool,
        point: impl Fn(Point) -> Point,
        placement: impl Fn(&Whole) -> Placement<Decimal>,
    ) -> Edit {
        let points: Vec<_> = self.points.iter().map(|old| point(*old)).collect();
        self.put(&points, mirrors, true, placement)
    }

    /// The Edit that gives every point its new place. Shapes that become a point or a line go away; shapes that move
    /// as a whole can only do so if something `flattens` them.
    fn put(
        &self,
        points: &[Point],
        mirrors: bool,
        flattens: bool,
        placement: impl Fn(&Whole) -> Placement<Decimal>,
    ) -> Edit {
        let shapes = self.shapes.iter().map(|held| {
            let mut shape = held.shape.clone();
            for (point, corner) in shape.points_mut().iter_mut().zip(held.corners) {
                *point = corner.map_or(*point, |at| points[at]);
            }
            let is_whole = held.corners[..shape.points().len()].iter().all(Option::is_some);
            let shape = if mirrors && is_whole { shape.flipped() } else { shape };
            match if is_whole && !flattens { Some(shape) } else { sound(shape) } {
                None => Change::Remove(held.line),
                Some(shape) => reshaped(held.line, shape, held.is_textured),
            }
        });
        shapes.chain(self.wholes.iter().map(|whole| whole.at(placement(whole)))).collect()
    }

    /// Where the selected points are after the same movement.
    pub fn moved_points(&self, by: &Placement<Decimal>) -> BTreeMap<VertexKey, Point> {
        keyed(put(by, &self.selected))
    }
}

/// `by * point` for many points. Terms that change nothing are left out, which in most movements are nearly all of them.
fn put(by: &Placement<Decimal>, points: &[Point]) -> Vec<Point> {
    // Far finer than any file, but products still fit into the numbers a processor is quick with.
    const PLACES: i32 = 26;
    let shorter = |value: Decimal| if value.scale() > PLACES { value.round_places(PLACES) } else { value };
    let factors =
        by.matrix.map(shorter).0.map(|row| row.0.map(|factor| (!factor.is_zero(), factor == Decimal::ONE, factor)));
    let put = |point: &Point| {
        let mut result = by.offset;
        for (row, sum) in factors.iter().zip(&mut result.0) {
            for ((_, is_one, factor), value) in row.iter().zip(point.0).filter(|((counts, ..), _)| *counts) {
                *sum = *sum + if *is_one { value } else { *factor * value };
            }
        }
        result
    };
    points.iter().map(put).collect()
}

/// The change that gives a line another shape. `is_textured` tells whether it is a `0 !:` line, see [`drawn`].
pub fn reshaped(line: LineId, shape: Shape, is_textured: bool) -> Change {
    if is_textured { Change::Replace(line, format!("0 !: {shape}")) } else { Change::Reshape(line, Arc::new(shape)) }
}

/// The shape of a line, and whether it is a `0 !:` line: one only for programs that show pictures on surfaces.
pub fn drawn(meaning: &Meaning) -> Option<(&Shape, bool)> {
    match meaning {
        Meaning::Shape(shape) => Some((shape, false)),
        Meaning::Textured(inner) => drawn(inner).map(|(shape, _)| (shape, true)),
        _ => None,
    }
}

/// The points that belong to a shape itself. The controls of a conditional line only tell when it is seen.
pub(crate) fn ends(shape: &Shape) -> &[Point] {
    match shape.kind() {
        ShapeKind::Conditional => &shape.points()[..2],
        _ => shape.points(),
    }
}
