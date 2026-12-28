use ldraw::{Change, Outline, Point, Reference, Shape, ShapeKind, flatten};
use mesh::{Placement, Vector, VertexKey};
use tools::adding::{Rules, distinct, uncrossed};
use tools::{Refusal, Select, Selection, keyed};
use viewport::{Frame, Held};

use crate::{Editor, FaceStyle, Problem, Step, Viewing};

/// What is added by pressing points.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Addition {
    /// A shape with as many points as its kind has.
    Shape(ShapeKind),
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
    /// The shape before, as long as nothing else was chosen to start from.
    last: Option<Box<Shape>>,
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
    /// Whether the next shape starts with a whole side of the one before, and not only with an end.
    const fn grows_at_sides(&self) -> bool {
        matches!(self, Self::Shape(ShapeKind::Triangle | ShapeKind::Quad | ShapeKind::Protractor))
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

    /// The points to start from: the nearest side among some, or only the nearest end of one.
    fn start(&self, sides: impl Iterator<Item = [Point; 2]>, whole: bool, to: [f64; 2]) -> Option<Vec<Point>> {
        if whole {
            return self.nearest(sides, to).map(Vec::from);
        }
        self.nearest(sides.flat_map(|side| side.map(|end| [end; 2])), to).map(|[end, _]| vec![end])
    }

    /// The side among some that is nearest to a place of the view. Where two sides meet, the one that faces the place
    /// counts and not the one that points at it.
    fn nearest(&self, sides: impl Iterator<Item = [Point; 2]>, to: [f64; 2]) -> Option<[Point; 2]> {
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
        Self { what, points: Vec::new(), next: None, last: None }
    }

    /// Whether something was pressed already.
    pub const fn has_begun(&self) -> bool {
        !self.points.is_empty()
    }

    /// The same after the pointer moved. What it starts from follows the pointer: Shift takes the nearest edge of the
    /// part, and Control keeps it as it is.
    #[must_use]
    pub fn hover(&self, touch: &Touch<'_>) -> Self {
        let next = if self.what == Addition::Shape(ShapeKind::Vertex) { None } else { touch.points.first().copied() };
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
        let shapes = touch.editor.part().map(|part| touch.editor.shown_shapes(part)).unwrap_or_default();
        let is_side = self.what.grows_at_sides() && self.points.len() > 1;
        let is_edge = |shape: &&Shape| shape.ends().len() == 2 || is_side && shape.kind().is_face();
        let sides = shapes.iter().map(|placed| &placed.shape).filter(is_edge).flat_map(Shape::sides);
        if let Some(points) = touch.start(sides, is_side, at) {
            (self.points, self.last) = (points, None);
        }
    }

    /// Puts the points in the order in which the next one fits best, which starts from the nearest side if there is a
    /// shape before.
    fn arrange(&mut self, touch: &Touch<'_>, at: [f64; 2]) {
        if let Some(last) = &self.last {
            self.points = touch.start(last.sides(), self.what.grows_at_sides(), at).unwrap_or_default();
        }
        let far = |point: Point| {
            let [x, y] = touch.shown(point);
            (x - at[0]).hypot(y - at[1])
        };
        match (&self.what, &self.points[..], self.next) {
            (Addition::Shape(ShapeKind::Quad | ShapeKind::Conditional), [a, b], _) if far(*a) < far(*b) => {
                self.points.swap(0, 1)
            }
            (Addition::Shape(ShapeKind::Quad), [a, b, c], Some(next)) => {
                self.points = uncrossed([*a, *b, *c, next])[..3].to_vec()
            }
            _ => {}
        }
    }

    /// Adds the points that are touched, and the shape if it has all of its points.
    pub fn press(&self, touch: &Touch<'_>) -> Pressed {
        let before = self.hover(touch);
        let rules = &touch.viewing.rules;
        let unchanged = |adding: &Self| Pressed { adding: adding.clone(), lines: Vec::new(), refusal: None };
        let on_screen = |point| touch.shown(point);
        let mut new: Vec<_> = keyed(touch.points.iter().copied()).into_values().collect();
        if let Some(pixels) = touch.viewing.merge_distance {
            new = distinct(new, f64::from(pixels), |point| flat(on_screen(point)));
        }
        new = distinct(new, rules.apart, |point| point);
        if new.is_empty() || self.what == Addition::Shape(ShapeKind::Vertex) {
            new = touch.cursor().into_iter().collect();
        }
        let kind = match &self.what {
            Addition::Shape(kind) => *kind,
            Addition::Subpart(name) => {
                let put = |at| Reference { colour: rules.colour, placement: Placement::at(at), name: name.clone() };
                let lines = new.first().map(|at| put(*at).to_string()).into_iter().collect();
                return Pressed { lines, ..unchanged(&before) };
            }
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
        adding.last = None;
        if adding.points.len() < kind.count() {
            return unchanged(&adding);
        }
        let is_clockwise = touch.editor.adds_clockwise();
        let rules = Rules {
            // Who looks for bends must be able to make them.
            allows_invalid: rules.allows_invalid || touch.viewing.eye().display.faces == FaceStyle::Flatness,
            ..rules.clone()
        };
        // Those that are hidden are there as well.
        let part = touch.editor.part();
        let there = part.map(|part| flatten(part.document(), part.file(), touch.editor.library()).shapes);
        match rules.shapes(kind, &adding.points, -touch.frame.away(), is_clockwise, &there.unwrap_or_default()) {
            Ok(shapes) => {
                let lines = shapes.iter().map(ToString::to_string).collect();
                let points = std::mem::take(&mut adding.points);
                let at = touch.at.or_else(|| points.last().map(|point| touch.shown(*point)));
                let last = match points[..] {
                    [a, b, c, d] if kind == ShapeKind::Quad => Some(Shape::quad(rules.colour, uncrossed([a, b, c, d]))),
                    _ => Shape::new(kind, rules.colour, &points),
                };
                adding.last = last.map(Box::new);
                at.into_iter().for_each(|at| adding.arrange(touch, at));
                Pressed { adding, lines, refusal: None }
            }
            Err(refusal) => {
                // Edges go on somewhere else then, as people follow a line that is there in part.
                let adding = if kind == ShapeKind::Line { Self::new(self.what.clone()) } else { before };
                Pressed { adding, lines: Vec::new(), refusal: Some(refusal) }
            }
        }
    }
}

/// A place of the screen among others, with nothing in front of each other.
fn flat([x, y]: [f64; 2]) -> Vector {
    Vector([x, y, 0.0])
}

impl Editor {
    /// Adds the lines that were made by pressing, without selecting them.
    pub fn add(&mut self, lines: Vec<String>) -> Result<(), Problem> {
        let edit = std::iter::once(Change::Insert(self.place(), lines)).collect();
        self.edit(&edit, Select::These(Selection::default()), Step::New)
    }

    /// Whether the corners of a surface that is added go clockwise around its front.
    pub(crate) fn adds_clockwise(&self) -> bool {
        let Some(part) = self.part() else { return false };
        let edit = std::iter::once(Change::Insert(self.place(), vec!["2 24 0 0 0 1 0 0".to_owned()])).collect();
        let Ok(applied) = part.document().apply(&edit) else { return false };
        let items = Outline::new(&applied.document).items;
        items.iter().any(|item| applied.inserted.contains(&item.line) && item.clockwise == Some(true))
    }
}
