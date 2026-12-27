mod motion;

use decimal::Decimal;
use mesh::{Placement, Vector};
use serde::{Deserialize, Serialize};
use tools::Axes;
use viewport::Frame;

use crate::snap::whole;
use crate::{Act, Editor, Form, Role, Sketch, Snap, Viewing};

pub use motion::Motion;
use motion::exact;

/// How things are moved by hand.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Handling {
    /// Whether the axes of the part count, and not those of the pivot.
    #[serde(skip)]
    pub is_global: bool,
    /// Whether neighbours still move after something was pasted.
    pub keeps_neighbours: bool,
    /// The axes that were chosen for the arrow keys. Without any, those of the handle that was touched last count.
    #[serde(skip)]
    pub axes: Axes,
    /// The handle that the pointer touched last, together with those before it if Control was held. It stays after the
    /// pointer left.
    #[serde(skip)]
    pub touched: Option<Handle>,
    /// What follows the pointer without a pressed button.
    #[serde(skip)]
    pub instant: Option<Handle>,
    /// How thick the handles are.
    pub look: HandleLook,
}

impl Handling {
    /// The axes on which the arrow keys work.
    pub fn working_axes(&self) -> Axes {
        if self.axes == Axes::NONE { self.touched.map_or(Axes::NONE, Handle::axes) } else { self.axes }
    }

    /// A pivot with the axes that count.
    pub fn pivot(&self, pivot: Placement<Decimal>) -> Placement<Decimal> {
        if self.is_global { Placement::at(pivot.offset) } else { pivot }
    }
}

/// How many times as thick as usual the parts of the handles are.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HandleLook {
    /// Lines.
    pub line: f64,
    /// The heads of arrows.
    pub head: f64,
    /// The boxes for scaling.
    pub box_size: f64,
    /// The dot in the middle.
    pub middle: f64,
    /// The outer ring.
    pub outer: f64,
    /// The rings around the axes.
    pub ring: f64,
    /// All of them, as large as the symbols of the page.
    pub all: f64,
}

impl Default for HandleLook {
    fn default() -> Self {
        Self { line: 1.0, head: 1.0, box_size: 1.0, middle: 1.0, outer: 1.0, ring: 1.0, all: 1.0 }
    }
}

/// Something that can be dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Handle {
    /// Moves along one, two or three axes.
    Move(Axes),
    /// Turns around an axis.
    Turn(usize),
    /// Turns around the direction to the viewer.
    Roll,
    /// Scales along one, two or three axes.
    Scale(Axes),
    /// Moves across the picture, straight or diagonally. It has no picture: it can be dragged anywhere.
    Pan,
}

impl Handle {
    /// The same together with one that was touched before, which keeps its axes. Rings don't work together.
    pub fn joined(self, before: Self) -> Self {
        match (self, before) {
            (Self::Move(axes), Self::Move(kept)) => Self::Move(axes.with(kept)),
            (Self::Scale(axes), Self::Scale(kept)) => Self::Scale(axes.with(kept)),
            _ => self,
        }
    }

    /// The same kind of movement on other axes. Around several axes at once means around the direction to the viewer.
    pub fn on(self, axes: Axes) -> Self {
        let mut each = axes.each();
        match (self, each.next(), each.next()) {
            (Self::Turn(_) | Self::Roll, Some(axis), None) => Self::Turn(axis),
            (Self::Turn(_) | Self::Roll, ..) => Self::Roll,
            (Self::Scale(_), ..) => Self::Scale(axes),
            (Self::Move(_) | Self::Pan, ..) => Self::Move(axes),
        }
    }

    /// Whether it does all that another one does.
    fn covers(self, other: Self) -> bool {
        self == other || self == other.joined(self)
    }

    /// The axes it works on.
    pub fn axes(self) -> Axes {
        match self {
            Self::Move(axes) | Self::Scale(axes) => axes,
            Self::Turn(axis) => Axes::only(axis),
            Self::Roll => Axes::ALL,
            Self::Pan => Axes::NONE,
        }
    }
}

/// How long an arrow is in a large view and in a small one, in pixels.
const ARROW: [f64; 2] = [68.0, 48.0];
/// Views with less than this in one direction are small.
const SMALL: f64 = 480.0;
/// The other sizes, as parts of the length of an arrow.
const RING: f64 = 0.8;
const OUTER_RING: f64 = 0.96;
const INNER_SCALE: f64 = 0.43;
const SQUARE: [f64; 2] = [0.25, 0.46];
/// Shorter arrows than this part of their length point at the viewer: they are not drawn, and dragging along them
/// can't follow the pointer.
const SHORTEST: f64 = 0.18;
/// How long arrows are at least while they are drawn.
const DRAWN: f64 = 0.6;
/// How near the pointer has to be, in pixels.
const REACH: f64 = 14.0;
/// Corners of a ring.
const CORNERS: usize = 48;

/// The handles in a view: how they look, which one is where, and what dragging them does. Everything only depends on
/// what is given here, so a drag can keep the handles of its start.
#[derive(Clone, Debug)]
pub struct Handles {
    pivot: Placement<Decimal>,
    /// The directions of the axes.
    axes: [Vector; 3],
    /// The middle, in pixels.
    middle: [f64; 2],
    /// The length of an arrow, in pixels.
    arrow: f64,
    act: Act,
    frame: Frame,
    look: HandleLook,
}

impl Viewing {
    /// The handles in a view, if it shows them: where there is something to move, or where they were put.
    pub fn handles(&self, editor: &Editor, eye: usize, frame: Frame) -> Option<Handles> {
        let part = editor.part().filter(|part| self.eyes[eye].part == Some(part.id()))?;
        let has_any = !part.selection().is_empty() || part.pivot.is_some();
        let shows = self.act != Act::Select && self.adding.is_none() && part.trial().is_none() && has_any;
        shows.then(|| Handles::new(editor.pivot(), self.act, frame, &self.handling))
    }
}

impl Handles {
    /// The handles for `act` on a pivot, as seen in a view.
    pub fn new(pivot: Placement<Decimal>, act: Act, frame: Frame, handling: &Handling) -> Self {
        let pivot = handling.pivot(pivot);
        let [x, y, _] = frame.project(pivot.offset.real()).0;
        let is_small = frame.area.width.min(frame.area.height) < SMALL;
        Self {
            pivot,
            axes: pivot.matrix.columns().map(|axis| axis.real().unit().unwrap_or_default()),
            middle: [x, y],
            arrow: ARROW[usize::from(is_small)],
            act,
            frame,
            look: handling.look,
        }
    }

    /// Where the handles are and which way they point, with the axes that count.
    pub const fn pivot(&self) -> &Placement<Decimal> {
        &self.pivot
    }

    /// A direction of the part on the screen, for something as long as one unit that fills a pixel.
    fn shown(&self, direction: Vector) -> [f64; 2] {
        let [right, up, _] = (self.frame.camera.orientation * direction).0;
        [right, -up]
    }

    /// The place on the screen this many pixels away from the middle.
    fn place(&self, direction: Vector) -> [f64; 2] {
        let [x, y] = self.shown(direction);
        [self.middle[0] + x, self.middle[1] + y]
    }

    /// Where the head of an arrow is, unless it points at the viewer. `part` is its length compared to a whole one.
    fn head(&self, axis: usize, part: f64) -> Option<[f64; 2]> {
        let length = length(self.shown(self.axes[axis]));
        (length >= SHORTEST).then(|| self.place(self.axes[axis] * (self.arrow * part / length.max(DRAWN))))
    }

    /// Corners of the small square for the two axes beside this one, unless it is seen from its edge.
    fn square(&self, axis: usize) -> Option<Vec<[f64; 2]>> {
        let [u, v] = [1, 2].map(|step| self.axes[(axis + step) % 3]);
        let is_flat = u.cross(v).dot(self.frame.away()).abs() < SHORTEST;
        let [near, far] = SQUARE.map(|part| part * self.arrow);
        let corners = [[near, near], [far, near], [far, far], [near, far]];
        (!is_flat).then(|| corners.map(|[a, b]| self.place(u * a + v * b)).to_vec())
    }

    /// Corners of a ring around a direction.
    fn ring(&self, around: Vector, part: f64) -> Vec<[f64; 2]> {
        let least = (0..3).min_by(|a, b| around[*a].abs().total_cmp(&around[*b].abs())).unwrap_or(0);
        let across = around.cross(Vector::AXES[least]).unit().unwrap_or_default();
        let radius = self.arrow * part;
        let corner = |at: usize| {
            let (sin, cos) = (std::f64::consts::TAU * at as f64 / CORNERS as f64).sin_cos();
            self.place((across * cos + around.cross(across) * sin) * radius)
        };
        (0..=CORNERS).map(corner).collect()
    }

    /// All handles that can be seen, those that win where several are at the same place first, and what is touched to
    /// hold them.
    fn all(&self) -> Vec<(Handle, Vec<[f64; 2]>)> {
        let (moves, turns, scales) = match self.act {
            Act::Select => (false, false, false),
            Act::Move => (true, false, false),
            Act::Rotate => (false, true, false),
            Act::Scale => (false, false, true),
            Act::All => (true, true, true),
        };
        let mut all = Vec::new();
        if moves != scales {
            let handle = if moves { Handle::Move } else { Handle::Scale };
            all.extend((0..3).filter_map(|axis| Some((handle(Axes::without(axis)), self.square(axis)?))));
        }
        for axis in 0..3 {
            let line = |part| Some(vec![self.middle, self.head(axis, part)?]);
            if scales && moves {
                // Only the box, as its line is the one of the arrow.
                all.extend(self.head(axis, INNER_SCALE).map(|at| (Handle::Scale(Axes::only(axis)), vec![at])));
            } else if scales {
                all.extend(line(1.0).map(|line| (Handle::Scale(Axes::only(axis)), line)));
            }
            if moves {
                all.extend(line(1.0).map(|line| (Handle::Move(Axes::only(axis)), line)));
            }
        }
        if turns {
            all.extend((0..3).map(|axis| (Handle::Turn(axis), self.ring(self.axes[axis], RING))));
            all.push((Handle::Roll, self.ring(self.frame.away(), OUTER_RING)));
        }
        all
    }

    /// The handle at a place of the view.
    pub fn at(&self, x: f64, y: f64) -> Option<Handle> {
        let far = |(handle, points): &(Handle, Vec<[f64; 2]>)| {
            let is_square = matches!(handle, Handle::Move(axes) | Handle::Scale(axes) if axes.each().count() == 2);
            if is_square && contains(points, [x, y]) { 0.0 } else { distance(points, [x, y]) }
        };
        let all = self.all();
        // The first one wins if several are equally near.
        let nearest = all.iter().map(|one| (one.0, far(one))).min_by(|a, b| a.1.total_cmp(&b.1));
        nearest.filter(|(_, far)| *far < REACH).map(|(handle, _)| handle)
    }

    /// Whether the arrow keys do what a handle does, if some axes are chosen for them.
    fn has_keys(&self, handle: Handle, keys: Axes) -> bool {
        match handle {
            Handle::Move(axes) => keys.with(axes) == keys,
            // With all handles they only move.
            _ if self.act == Act::All => false,
            Handle::Scale(axes) => keys.with(axes) == keys,
            Handle::Turn(axis) => keys != Axes::ALL && keys.0[axis],
            Handle::Roll => keys == Axes::ALL,
            Handle::Pan => false,
        }
    }

    /// How the handles look while one is [`touched`](Handling::touched) or held, and with the axes that were chosen for
    /// the arrow keys.
    pub fn sketches(&self, touched: Option<Handle>, keys: Axes) -> Vec<Sketch> {
        const WIDTH: f64 = 2.5;
        const HELD_WIDTH: f64 = 4.0;
        const HEAD: f64 = 10.0;
        const BOX: f64 = 9.0;
        const MIDDLE: f64 = 4.0;
        const OUTLINE: f64 = 1.5;
        let look = self.look;
        let thick = |width: f64, factor: f64| width * factor * look.all;
        let mut sketches = Vec::new();
        // Squares are below the arrows, and what wins under the pointer is on top.
        for (handle, points) in self.all().into_iter().rev() {
            let is_touched = touched.is_some_and(|touched| touched.covers(handle));
            let (role, is_held) = match handle {
                _ if self.has_keys(handle, keys) => (Role::Held, true),
                _ if is_touched => (if keys == Axes::NONE { Role::Held } else { Role::Quiet }, true),
                Handle::Roll | Handle::Pan => (Role::Quiet, false),
                _ => (Role::Axis(self.colour(handle)), false),
            };
            let line = |points, factor| {
                let width = thick(if is_held { HELD_WIDTH } else { WIDTH }, factor);
                Sketch { form: Form::Line { points, width }, role }
            };
            match (handle, &points[..]) {
                (Handle::Turn(_), _) => sketches.push(line(points, look.ring)),
                (Handle::Roll | Handle::Pan, _) => sketches.push(line(points, look.outer)),
                (Handle::Move(_) | Handle::Scale(_), [_, _, _, ..]) => {
                    sketches.push(Sketch { form: Form::Area(points), role });
                }
                (Handle::Move(axes) | Handle::Scale(axes), [.., head]) => {
                    let head = *head;
                    if points.len() > 1 {
                        sketches.push(line(points, look.line));
                    }
                    let form = if matches!(handle, Handle::Move(_)) {
                        Form::Dot { at: head, radius: thick(HEAD, look.head) }
                    } else {
                        let half = thick(BOX, look.box_size);
                        let corners = [[-half, -half], [half, -half], [half, half], [-half, half]];
                        Form::Area(corners.map(|[x, y]| [head[0] + x, head[1] + y]).to_vec())
                    };
                    let words = axes.each().map(|axis| ["X", "Y", "Z"][axis]).collect();
                    sketches.extend([
                        Sketch { form, role },
                        Sketch { form: Form::Words { at: head, words }, role: Role::OnColour },
                    ]);
                }
                _ => {}
            }
        }
        if self.act != Act::Select {
            let radius = thick(MIDDLE, look.middle);
            let dot = |radius, role| Sketch { form: Form::Dot { at: self.middle, radius }, role };
            sketches.extend([dot(radius + OUTLINE, Role::Ink), dot(radius, Role::OnColour)]);
        }
        sketches
    }

    /// The axis whose colour a handle has: its own, or for two axes the one at right angles to both.
    fn colour(&self, handle: Handle) -> usize {
        let axes = handle.axes();
        let is_square = axes.each().count() == 2;
        (0..3).find(|axis| axes.0[*axis] != is_square).unwrap_or(0)
    }

    /// What dragging a handle from one place of the view to another does, in whole steps. It counts the whole way, so
    /// it makes no difference how often this is asked on the way.
    pub fn motion(&self, handle: Handle, from: [f64; 2], to: [f64; 2], snap: &Snap) -> Motion {
        match handle {
            Handle::Move(axes) => {
                let ways = self.ways(axes, from, to);
                let shifts = snap.shifts();
                Motion::Move(Vector([0, 1, 2].map(|axis| whole(ways[axis], shifts[axis]))))
            }
            Handle::Pan => {
                let [right, up, _] = self.frame.camera.orientation.0;
                let scale = self.frame.camera.scale;
                let way = [(to[0] - from[0]) / scale, (from[1] - to[1]) / scale];
                // Nearly diagonal ways count in both directions, all others only in the larger one.
                const DIAGONAL: f64 = 0.2;
                let difference = way[0].abs() - way[1].abs();
                let is_diagonal = difference.abs() < DIAGONAL * way[0].hypot(way[1]);
                let step = snap.steps().shift;
                let across = if is_diagonal || difference > 0.0 { whole(way[0], step) } else { Decimal::ZERO };
                let along = if is_diagonal || difference < 0.0 { whole(way[1], step) } else { Decimal::ZERO };
                Motion::Pan(exact(right) * across + exact(up) * along)
            }
            Handle::Turn(axis) => {
                let degrees = self.degrees(self.axes[axis], from, to);
                Motion::Turn(Axes::only(axis), whole(degrees, snap.steps().turn))
            }
            Handle::Roll => {
                let toward = -self.frame.away();
                Motion::Roll(exact(toward), whole(self.degrees(toward, from, to), snap.steps().turn))
            }
            Handle::Scale(axes) => {
                let grown = if axes == Axes::ALL {
                    let far = |[x, y]: [f64; 2]| (x - self.middle[0]).hypot(y - self.middle[1]);
                    far(to) - far(from)
                } else {
                    let ways = self.ways(axes, from, to);
                    ways.0.iter().sum::<f64>() / axes.each().count().max(1) as f64 * self.frame.camera.scale
                };
                Motion::Scale(axes, snap.factor(snap.steps_to(1.0 + grown / self.arrow)))
            }
        }
    }

    /// How far the pointer moved along some axes, in units. What it moved beside them doesn't count.
    fn ways(&self, axes: Axes, from: [f64; 2], to: [f64; 2]) -> Vector {
        let scale = self.frame.camera.scale;
        let way = [(to[0] - from[0]) / scale, (to[1] - from[1]) / scale];
        let shown: Vec<_> = axes.each().map(|axis| self.shown(self.axes[axis])).collect();
        // The shortest combination of the axes that looks like the way: its parts are found along the two directions
        // in which the axes reach farthest and least far on the screen.
        let sum = |term: &dyn Fn(&[f64; 2]) -> f64| shown.iter().map(term).sum::<f64>();
        let (xx, xy, yy) = (sum(&|[x, _]| x * x), sum(&|[x, y]| x * y), sum(&|[_, y]| y * y));
        let angle = 0.5 * (2.0 * xy).atan2(xx - yy);
        let mut result = Vector::ZERO;
        let mut follows = false;
        for direction in [[angle.cos(), angle.sin()], [-angle.sin(), angle.cos()]] {
            let reach = sum(&|axis| dot(*axis, direction).powi(2));
            if reach > SHORTEST * SHORTEST {
                follows = true;
                for (axis, shown) in axes.each().zip(&shown) {
                    result[axis] += dot(*shown, direction) * dot(way, direction) / reach;
                }
            }
        }
        if !follows {
            // An axis that points at the viewer: up is away.
            for axis in axes.each() {
                let away = self.axes[axis].dot(self.frame.away());
                result[axis] = -way[1] * away.signum();
            }
        }
        result
    }

    /// How far the pointer turned around a direction through the middle, in degrees.
    fn degrees(&self, around: Vector, from: [f64; 2], to: [f64; 2]) -> f64 {
        let [right, up, away] = self.frame.camera.orientation.0;
        let facing = around.dot(away);
        if facing.abs() < SHORTEST {
            // The ring is seen from its edge, so its front follows the pointer.
            let front = self.shown(around.cross(-away));
            let radius = self.arrow * RING;
            return (dot([to[0] - from[0], to[1] - from[1]], front) / radius).to_degrees();
        }
        let arm = |[x, y]: [f64; 2]| {
            let flat = right * (x - self.middle[0]) - up * (y - self.middle[1]);
            flat - away * (flat.dot(around) / facing)
        };
        let (from, to) = (arm(from), arm(to));
        around.dot(from.cross(to)).atan2(from.dot(to)).to_degrees()
    }
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn length(way: [f64; 2]) -> f64 {
    way[0].hypot(way[1])
}

/// How far a place is from a line through some points.
fn distance(points: &[[f64; 2]], to: [f64; 2]) -> f64 {
    let flat = |[x, y]: [f64; 2]| Vector([x, y, 0.0]);
    let from = |a, b| (mesh::nearest_on_segment(flat(to), [flat(a), flat(b)]) - flat(to)).length();
    match points {
        [only] => from(*only, *only),
        _ => points.windows(2).map(|pair| from(pair[0], pair[1])).fold(f64::INFINITY, f64::min),
    }
}

/// Whether a place is inside of a surface without dents.
fn contains(corners: &[[f64; 2]], [x, y]: [f64; 2]) -> bool {
    let sides = corners.iter().zip(corners.iter().cycle().skip(1));
    let mut signs = sides.map(|(a, b)| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]) > 0.0);
    let first = signs.next();
    signs.all(|sign| Some(sign) == first)
}
