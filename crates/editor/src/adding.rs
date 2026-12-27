use ldraw::Point;

/// What is added by pressing points.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Addition {
    /// A single point.
    Point,
    /// An edge.
    Line,
    /// A surface with three corners.
    Triangle,
    /// A surface with four corners.
    Quad,
    /// An edge with two control points.
    Conditional,
    /// Shows how far two points are apart.
    Distance,
    /// Shows an angle.
    Angle,
    /// Another file, by its name in a line of type 1.
    Subpart(String),
}

/// A shape on its way into the part.
#[derive(Clone, Debug, PartialEq)]
pub struct Adding {
    /// What it will be.
    pub what: Addition,
    /// The points it has so far.
    pub points: Vec<Point>,
    /// Where the next point would be now.
    pub next: Option<Point>,
}

impl Adding {
    /// Starts without any point.
    pub const fn new(what: Addition) -> Self {
        Self { what, points: Vec::new(), next: None }
    }
}
