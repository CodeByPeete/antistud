use ldraw::{Change, Outline, Placed, Point, Reference, ShapeKind, flatten};
use mesh::{Placement, Vector, VertexKey};
use tools::adding::{Rules, uncrossed};
use tools::{Refusal, Select, Selection};
use viewport::Frame;

use crate::{Editor, FaceStyle, Held, Problem, Step, Viewing};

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

/// A shape on its way into the part. The next one starts at the nearest side of the one before.
#[derive(Clone, Debug, PartialEq)]
pub struct Adding {
    /// What it will be.
    pub what: Addition,
    /// The points it has so far.
    pub points: Vec<Point>,
    /// Where the next point would be now.
    pub next: Option<Point>,
    /// The corners of the shape before, as long as nothing else was chosen to start from.
    last: Vec<Point>,
}

/// What a pointer touches in a view.
#[derive(Clone, Copy, Debug)]
pub struct Touch<'a> {
    /// The parts.
    pub editor: &'a Editor,
    /// How the user looks at them.
    pub viewing: &'a Viewing,
    /// The view.
    pub frame: &'a Frame,
    /// The points of the part under the pointer, or in the rectangle that was drawn.
    pub points: &'a [Point],
    /// The place of the pointer in the view, except if a rectangle was drawn.
    pub at: Option<[f64; 2]>,
    /// The keys that are held.
    pub held: Held,
}

/// What came of pressing while something is added.
#[derive(Clone, Debug, PartialEq)]
pub struct Pressed {
    /// How it goes on.
    pub adding: Adding,
    /// The lines that are new.
    pub lines: Vec<String>,
    /// Why there are none, if there could have been.
    pub refusal: Option<Refusal>,
}

impl Addition {
    /// The kind of shape, except for whole files.
    const fn kind(&self) -> Option<ShapeKind> {
        Some(match self {
            Self::Point => ShapeKind::Vertex,
            Self::Line => ShapeKind::Line,
            Self::Triangle => ShapeKind::Triangle,
            Self::Quad => ShapeKind::Quad,
            Self::Conditional => ShapeKind::Conditional,
            Self::Distance => ShapeKind::Distance,
            Self::Angle => ShapeKind::Protractor,
            Self::Subpart(_) => return None,
        })
    }

    /// Whether the next shape starts with a whole side of the one before, and not only with an end.
    const fn grows_at_sides(&self) -> bool {
        matches!(self, Self::Triangle | Self::Quad | Self::Angle)
    }
}

impl Touch<'_> {
    fn shown(&self, point: Point) -> [f64; 2] {
        let [x, y, _] = self.frame.project(point.real()).0;
        [x, y]
    }

    /// The place of the pointer on the steps of movements.
    fn cursor(&self) -> Option<Point> {
        self.at.map(|[x, y]| self.viewing.snap.place(self.frame.unproject(x, y)))
    }

    fn shapes(&self) -> Vec<Placed> {
        let part = self.editor.part();
        part.map(|part| flatten(part.document(), part.file(), self.editor.library()).shapes).unwrap_or_default()
    }

    /// The side among some that is nearest to a place of the view. Where two sides meet, the one that faces the place
    /// counts and not the one that points at it.
    fn nearest(&self, sides: impl Iterator<Item = [Point; 2]>, to: [f64; 2]) -> Option<[Point; 2]> {
        let flat = |[x, y]: [f64; 2]| Vector([x, y, 0.0]);
        let far = |side: &[Point; 2]| {
            let side = side.map(|point| flat(self.shown(point)));
            let middle = side[0].toward(side[1], 0.5);
            (mesh::nearest_on_segment(flat(to), side) - flat(to)).length() + 1e-6 * (middle - flat(to)).length()
        };
        sides.map(|side| (far(&side), side)).min_by(|(a, _), (b, _)| a.total_cmp(b)).map(|(_, side)| side)
    }
}

impl Adding {
    /// Starts without any point.
    pub const fn new(what: Addition) -> Self {
        Self { what, points: Vec::new(), next: None, last: Vec::new() }
    }

    /// Whether something was pressed already.
    pub const fn has_begun(&self) -> bool {
        !self.points.is_empty()
    }

    /// The same after the pointer moved. What it starts from follows the pointer: Shift takes the nearest edge of the
    /// part, and Control keeps it as it is.
    #[must_use]
    pub fn hover(&self, touch: &Touch<'_>) -> Self {
        let next = if self.what == Addition::Point { None } else { touch.points.first().copied() };
        let mut adding = Self { next: next.or_else(|| touch.cursor()), ..self.clone() };
        let Some(at) = touch.at.filter(|_| adding.has_begun() && !touch.held.control) else { return adding };
        if touch.held.shift {
            adding.start_at_edge(touch, at);
        }
        adding.arrange(touch, at);
        adding
    }

    /// Starts from the nearest edge of the part, or only from one of its ends.
    fn start_at_edge(&mut self, touch: &Touch<'_>, at: [f64; 2]) {
        let shapes = touch.shapes();
        let is_side = self.what.grows_at_sides() && self.points.len() > 1;
        let sides = shapes.iter().flat_map(|placed| match (placed.shape.kind(), placed.shape.points()) {
            (ShapeKind::Line | ShapeKind::Distance | ShapeKind::Conditional, [a, b, ..]) if is_side => vec![[*a, *b]],
            (ShapeKind::Line | ShapeKind::Distance | ShapeKind::Conditional, [a, b, ..]) => vec![[*a; 2], [*b; 2]],
            (ShapeKind::Triangle | ShapeKind::Quad, corners) if is_side => sides(corners).collect(),
            _ => Vec::new(),
        });
        if let Some([a, b]) = touch.nearest(sides, at) {
            self.points = if is_side { vec![a, b] } else { vec![a] };
            self.last.clear();
        }
    }

    /// Puts the points in the order in which the next one fits best, which starts from the nearest side if there is a
    /// shape before.
    fn arrange(&mut self, touch: &Touch<'_>, at: [f64; 2]) {
        if self.what.grows_at_sides() {
            self.points = touch.nearest(sides(&self.last), at).map_or(self.points.clone(), Vec::from);
        } else if let [a, b, ..] = self.last[..] {
            self.points = touch.nearest([[a; 2], [b; 2]].into_iter(), at).map_or(Vec::new(), |[end, _]| vec![end]);
        }
        let far = |point: Point| {
            let [x, y] = touch.shown(point);
            (x - at[0]).hypot(y - at[1])
        };
        match (&self.what, &self.points[..], self.next) {
            (Addition::Quad | Addition::Conditional, [a, b], _) if far(*a) < far(*b) => self.points.swap(0, 1),
            (Addition::Quad, [a, b, c], Some(next)) => self.points = uncrossed([*a, *b, *c, next])[..3].to_vec(),
            _ => {}
        }
    }

    /// Adds the points that are touched, and the shape if it has all of its points.
    pub fn press(&self, touch: &Touch<'_>) -> Pressed {
        let before = self.hover(touch);
        let rules = &touch.viewing.rules;
        let unchanged = |adding: &Self| Pressed { adding: adding.clone(), lines: Vec::new(), refusal: None };
        let mut new = rules.distinct(touch.points.iter().copied(), |point| touch.shown(point));
        if new.is_empty() || self.what == Addition::Point {
            new = touch.cursor().into_iter().collect();
        }
        let Some(kind) = self.what.kind() else {
            let name = if let Addition::Subpart(name) = &self.what { name.clone() } else { String::new() };
            let put = |at: Point| Reference { colour: rules.colour, placement: Placement::at(at), name: name.clone() };
            return Pressed {
                lines: new.first().map(|at| put(*at).to_string()).into_iter().collect(),
                ..unchanged(&before)
            };
        };
        let mut adding = before.clone();
        let is_there =
            |point: &Point| before.points.iter().any(|other| VertexKey::new(*other) == VertexKey::new(*point));
        if new.len() > kind.count() {
            new.retain(|point| !is_there(point));
        }
        if new.len() == kind.count() {
            adding.points = new;
        } else if new.is_empty() || before.points.len() + new.len() > kind.count() {
            return unchanged(&before);
        } else if new.iter().any(is_there) {
            let refusal = Some(Refusal::Impossible("This point is there already".into()));
            return Pressed { refusal, ..unchanged(&before) };
        } else {
            adding.points.extend(new);
        }
        adding.last.clear();
        if adding.points.len() < kind.count() {
            return unchanged(&adding);
        }
        let is_clockwise = touch.editor.adds_clockwise();
        let rules = Rules {
            // Who looks for bends must be able to make them.
            allows_invalid: rules.allows_invalid || touch.viewing.eye().display.faces == FaceStyle::Flatness,
            ..rules.clone()
        };
        match rules.shapes(kind, &adding.points, -touch.frame.away(), is_clockwise, &touch.shapes()) {
            Ok(shapes) => {
                let lines = shapes.iter().map(ToString::to_string).collect();
                let points = std::mem::take(&mut adding.points);
                let at = touch.at.or_else(|| points.last().map(|point| touch.shown(*point)));
                adding.last = match points[..] {
                    [a, b, c, d] if kind == ShapeKind::Quad => uncrossed([a, b, c, d]).to_vec(),
                    _ => points,
                };
                at.into_iter().for_each(|at| adding.arrange(touch, at));
                Pressed { adding, lines, refusal: None }
            }
            Err(refusal) => {
                // Edges go on somewhere else then, as people follow a line that is there in part.
                let adding = if kind == ShapeKind::Line { Self::new(Addition::Line) } else { before };
                Pressed { adding, lines: Vec::new(), refusal: Some(refusal) }
            }
        }
    }
}

/// The sides of a surface.
fn sides(corners: &[Point]) -> impl Iterator<Item = [Point; 2]> {
    corners.iter().zip(corners.iter().cycle().skip(1)).map(|(from, to)| [*from, *to])
}

impl Editor {
    /// Adds the lines that were made by pressing, without selecting them.
    pub fn add(&mut self, lines: Vec<String>) -> Result<(), Problem> {
        let edit = std::iter::once(Change::Insert(self.place(), lines)).collect();
        self.edit(&edit, Select::These(Selection::default()), Step::New)
    }

    /// Whether the corners of a surface that is added go clockwise around its front.
    fn adds_clockwise(&self) -> bool {
        let Some(part) = self.part() else { return false };
        let edit = std::iter::once(Change::Insert(self.place(), vec!["2 24 0 0 0 1 0 0".to_owned()])).collect();
        let Ok(applied) = part.document().apply(&edit) else { return false };
        let items = Outline::new(&applied.document).items;
        items.iter().any(|item| applied.inserted.contains(&item.line) && item.clockwise == Some(true))
    }
}
