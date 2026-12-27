use std::collections::HashSet;
use std::fmt;

use mesh::{Profile, Segment, Sweep, Swept, Vector, VertexKey};

use crate::{Colour, Point, Shape, ShapeKind};

/// The colours of the two paths.
const PATHS: [u32; 2] = [1, 2];
/// The colours of the shape at the start and of the one it changes into.
const SHAPES: [u32; 2] = [5, 13];
/// The colours of the lines that tell where these shapes are, how large, and how they are turned.
const DIRECTIONS: [u32; 2] = [4, 12];
/// Points of the shape that touch a line in this colour leave an edge along the path.
const RIDGES: u32 = 7;

/// Why nothing can be led along these lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SweepFault {
    /// There isn't exactly one line for the direction of the first shape.
    Direction,
    /// There are several lines for the direction of the second shape.
    SecondDirection,
    /// There is no path or no shape.
    Missing,
    /// The two paths don't have equally many lines, or one of them isn't connected.
    Paths,
    /// The two shapes don't have equally many lines.
    Shapes,
    /// There would be too many surfaces.
    TooLarge,
}

impl fmt::Display for SweepFault {
    /// A sentence without its full stop.
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Direction => {
                "Exactly one line in colour 4 must go from the first path to the second beside the shape"
            }
            Self::SecondDirection => "Only one line can have colour 12, which gives the direction of the second shape",
            Self::Missing => "Paths need lines in colours 1 and 2, the shape needs lines in colour 5",
            Self::Paths => "Both paths (colours 1 and 2) need equally many lines, each in one piece",
            Self::Shapes => "Both shapes (colours 5 and 13) need equally many lines",
            Self::TooLarge => "This would make too many surfaces; allow longer pieces",
        })
    }
}

impl std::error::Error for SweepFault {}

/// Leads the shape that is drawn with some lines along the paths that are drawn with others. What a line stands for is
/// told by its colour: 1 and 2 are the paths, 5 is the shape, 4 its direction, 13 and 12 are a second shape that it
/// changes into, and 7 touches the points that leave edges.
pub fn swept<'a>(shapes: impl IntoIterator<Item = &'a Shape>, sweep: &Sweep) -> Result<Swept, SweepFault> {
    let lines: Vec<_> = shapes.into_iter().filter(|shape| shape.kind() == ShapeKind::Line).collect();
    let of = |code: u32| -> Vec<[Point; 2]> {
        let own = lines.iter().filter(|line| line.colour == Colour::Code(code));
        own.filter_map(|line| line.points().try_into().ok()).collect()
    };
    let real = |lines: &[[Point; 2]]| -> Vec<Segment> { lines.iter().map(|line| line.map(Vector::real)).collect() };
    let [first, second] = SHAPES.map(of);
    let ([direction], others) = (&of(DIRECTIONS[0])[..], of(DIRECTIONS[1])) else { return Err(SweepFault::Direction) };
    let (second, second_direction) = match others[..] {
        [] => (first.clone(), *direction),
        [direction] => (second, direction),
        _ => return Err(SweepFault::SecondDirection),
    };
    let paths = PATHS.map(of).map(|path| real(&path));
    if first.is_empty() || second.is_empty() || paths.iter().any(Vec::is_empty) {
        return Err(SweepFault::Missing);
    }
    if first.len() != second.len() {
        return Err(SweepFault::Shapes);
    }
    let marked: HashSet<_> = of(RIDGES).into_iter().flatten().map(VertexKey::new).collect();
    let mut known = HashSet::new();
    let ends = (0..first.len()).flat_map(|line| [(line, 0), (line, 1)]);
    let ridges = ends.filter(|(line, end)| {
        let keys = [&first, &second].map(|shape| VertexKey::new(shape[*line][*end]));
        marked.contains(&keys[0]) && known.insert(keys)
    });
    let ridges: Vec<_> = ridges.collect();
    let profile = |segments, direction: [Point; 2]| Profile { segments, direction: direction.map(Vector::real) };
    let (first, second) = (real(&first), real(&second));
    let shapes = [profile(&first, *direction), profile(&second, second_direction)];
    let is_uneven = paths[0].len() != paths[1].len();
    let result = if is_uneven { None } else { sweep.along([&paths[0], &paths[1]], shapes, &ridges) };
    result.ok_or(if is_uneven { SweepFault::Paths } else { SweepFault::TooLarge })
}
