//! Round primitives: circles, discs, rings, cones, cylinders, tori and spheres with any number of edges.

use decimal::Decimal;
use mesh::{Scalar, Vector};

use crate::{Colour, Document, Point, Shape, ShapeKind};

/// What a round primitive is. All of them have the radius 1 unless they say something else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Edges around a circle.
    Circle,
    /// A full circle or a sector of it.
    Disc,
    /// What a disc leaves of the square around it.
    NegativeDisc,
    /// The same, but cut off where the circle ends.
    TruncatedNegativeDisc,
    /// What a disc leaves of a polygon with 16 sides around it.
    Tangent,
    /// The piece of a disc that a straight line cuts off.
    Chord,
    /// A flat surface between two circles.
    Ring(Band),
    /// A surface between two circles, the inner one a unit lower.
    Cone(Band),
    /// A tube with a height of 1.
    Cylinder,
    /// The same without conditional lines.
    PlainCylinder,
    /// A tube cut by a slope that starts at the bottom.
    SlopedCylinder,
    /// The part that such a slope cuts off.
    ConvexSlopedCylinder,
    /// A tube that gets one unit higher with every quarter.
    HelicalCylinder,
    /// Its upper edge.
    HelicalEdge,
    /// A ring with a round cross section.
    Torus(Torus),
    /// An eighth of a ball.
    Sphere,
}

/// The two circles of a ring or a cone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    /// The inner radius.
    pub size: Decimal,
    /// How much larger the outer radius is.
    pub width: Decimal,
}

/// The sizes of a torus. It is written so that the larger circle has the radius 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Torus {
    /// Which part of the cross section it has.
    pub side: Side,
    /// The edges of a full cross section.
    pub across: u32,
    /// The radius of the circle that the tube follows.
    pub major: Decimal,
    /// The radius of the tube.
    pub minor: Decimal,
}

/// A part of the cross section of a torus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The quarter that faces the middle.
    Inside,
    /// The quarter that faces outwards.
    Outside,
    /// All of it.
    Tube,
}

/// How many edges a circle has at most when primitives are shown with finer curves: a multiple of 8 from 8 to 96.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quality(u32);

impl Quality {
    /// The nearest possible quality that isn't above the typed one.
    pub fn new(typed: u32) -> Self {
        Self((typed - typed % 8).clamp(8, 96))
    }

    /// The number of edges.
    pub const fn edges(self) -> u32 {
        self.0
    }
}

impl Default for Quality {
    fn default() -> Self {
        Self(56)
    }
}

/// A round primitive with a number of edges. Every value can be made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Primitive {
    form: Form,
    divisions: u32,
    segments: u32,
    clockwise: bool,
}

impl Primitive {
    /// A primitive with `segments` edges out of `divisions` that a full circle has. Nothing if there are fewer than 3
    /// divisions, more segments than divisions, a size that isn't above 0, or a sphere whose divisions 4 doesn't
    /// divide.
    pub fn new(form: Form, divisions: u32, segments: u32, clockwise: bool) -> Option<Self> {
        let sizes = match form {
            Form::Ring(band) | Form::Cone(band) => !band.size.is_negative() && band.width > Decimal::ZERO,
            Form::Torus(torus) => torus.across >= 3 && torus.major > Decimal::ZERO && torus.minor > Decimal::ZERO,
            Form::Sphere => divisions.is_multiple_of(4),
            _ => true,
        };
        let is_possible = sizes && divisions >= 3 && (1..=divisions).contains(&segments);
        is_possible.then_some(Self { form, divisions, segments, clockwise })
    }

    /// The primitive that shows a file of the library with more or fewer edges, if the file is a primitive that has
    /// such a form. The name of the file says that, and for a torus the comments in it.
    pub fn finer(name: &str, file: &Document, quality: Quality) -> Option<Self> {
        let name = name.to_lowercase().replace('\\', "/");
        let name = name.strip_suffix(".dat")?;
        let name = match name.split_once('/') {
            None => name,
            Some(("48", name)) if quality.edges() > 48 => name,
            Some(_) => return None,
        };
        let (form, fraction) = named(name).or_else(|| torus_in(name, file, quality))?;
        let [segments, divisions] = reduced(fraction)?;
        let times = (quality.edges() / divisions).max(1);
        Self::new(form, divisions * times, segments * times, false)
    }

    /// What it looks like.
    pub const fn form(&self) -> &Form {
        &self.form
    }

    /// Its lines, triangles and quads, then its conditional lines.
    pub fn shapes(&self) -> Vec<Shape> {
        // Coordinates that several files share must be the same in all of them, so everything is rounded alike.
        self.build(|value| match self.form {
            Form::Sphere => value.round_places(7),
            _ => value.round_places(8).round_places(4),
        })
    }

    /// The same without rounding, for sizes that fit to scaled primitives: the points of the circle have 4 places, as
    /// everywhere, and are only multiplied.
    pub fn exact_shapes(&self) -> Vec<Shape> {
        self.build(|value| value)
    }

    fn build(&self, finish: impl Fn(Decimal) -> Decimal) -> Vec<Shape> {
        let one = Decimal::ONE;
        let height = |step: i64| Decimal::from(4 * step as i32).over(self.count(self.divisions)).unwrap_or_default();
        let shapes = match self.form {
            Form::Circle => self.steps(|a, b| Shape::line(Colour::EDGE, [self.at(a), self.at(b)])),
            Form::HelicalEdge => self
                .steps(|a, b| Shape::line(Colour::EDGE, [a, b].map(|step| raised(self.at(step), one, height(step))))),
            Form::Disc => self.steps(|a, b| Shape::triangle(Colour::MAIN, [Point::ZERO, self.at(a), self.at(b)])),
            Form::Chord => self.steps(|a, b| Shape::triangle(Colour::MAIN, [self.at(0), self.at(a), self.at(b)])),
            Form::NegativeDisc => self.around(4, None),
            Form::TruncatedNegativeDisc => self.around(4, Some(self.at(self.segments.into())[2])),
            Form::Tangent => self.around(16, None),
            Form::Ring(Band { size, width }) => {
                let flat = |radius| move |point, _| raised(point, radius, Decimal::ZERO);
                self.wall(flat(size), flat(size + width), None)
            }
            Form::Cone(Band { size, width }) => {
                let bottom = |point, _| raised(point, size + width, Decimal::ZERO);
                let top = |point, _| raised(point, size, one);
                // At the tip of a full cone all points of the upper circle are the same one.
                self.wall(bottom, top, Some(if size.is_zero() { &bottom } else { &top }))
            }
            Form::Cylinder | Form::PlainCylinder => {
                let top = |point, _| raised(point, one, one);
                let sides: Side3<'_> = &top;
                self.wall(|point, _| point, top, (self.form == Form::Cylinder).then_some(sides))
            }
            Form::SlopedCylinder => {
                let top = |point: Point, step| raised(point, one, one - self.at(step)[0]);
                self.wall(|point, _| point, top, Some(&top))
            }
            Form::ConvexSlopedCylinder => {
                let mirrored = |point: Point, _| Vector([-point[0], point[1], point[2]]);
                let top = |point: Point, _| Vector([-point[0], point[0], point[2]]);
                self.wall(mirrored, top, Some(&mirrored))
            }
            Form::HelicalCylinder => {
                let top = |point, step| raised(point, one, height(step));
                self.wall(|point, _| point, top, Some(&|point, _| point))
            }
            Form::Torus(torus) => self.torus(&torus),
            Form::Sphere => self.sphere(),
        };
        let flips = self.clockwise != (self.form == Form::ConvexSlopedCylinder);
        let finished = |shape: Shape| {
            let shape = whole(shape.map(|point| point.map(&finish)))?;
            Some(if flips { shape.flipped() } else { shape })
        };
        shapes.into_iter().filter_map(finished).collect()
    }

    /// The point of the circle after so many edges, with 4 places like in every primitive.
    fn at(&self, step: i64) -> Point {
        on_circle(step, self.divisions)
    }

    const fn is_closed(&self) -> bool {
        self.segments == self.divisions
    }

    fn count(&self, number: u32) -> Decimal {
        Decimal::from(number as i32)
    }

    fn steps(&self, make: impl Fn(i64, i64) -> Shape) -> Vec<Shape> {
        (0..self.segments.into()).map(|step| make(step, step + 1)).collect()
    }

    /// Where the circle would go on in a straight line behind its first or its last point.
    fn beyond(&self, step: i64, direction: f64) -> Point {
        let edge = std::f64::consts::TAU / f64::from(self.divisions);
        // With 4 edges or fewer, that line never meets the direction of the next point.
        let length = direction * if self.divisions > 4 { edge.tan() } else { 1.0 };
        let (sin, cos) = (edge * step as f64).sin_cos();
        Vector([cos - sin * length, 0.0, sin + cos * length]).map(rounded)
    }

    /// Quads between two curves, which both follow the circle. `sides` gives the control points of the conditional
    /// lines between the quads, from a neighbour on the circle and the number of the line.
    fn wall(
        &self,
        bottom: impl Fn(Point, i64) -> Point,
        top: impl Fn(Point, i64) -> Point,
        sides: Option<Side3<'_>>,
    ) -> Vec<Shape> {
        let ends = |step| [top(self.at(step), step), bottom(self.at(step), step)];
        let mut shapes = self.steps(|a, b| {
            let ([above, below], [next_above, next_below]) = (ends(a), ends(b));
            Shape::quad(Colour::MAIN, [next_below, below, above, next_above])
        });
        if let Some(sides) = sides {
            let last = i64::from(self.segments);
            shapes.extend((0..=last - i64::from(self.is_closed())).map(|step| {
                let is_open = |end| !self.is_closed() && step == end;
                let before = if is_open(0) { self.beyond(step, -1.0) } else { self.at(step - 1) };
                let after = if is_open(last) { self.beyond(step, 1.0) } else { self.at(step + 1) };
                Shape::conditional(Colour::EDGE, ends(step), [sides(before, step), sides(after, step)])
            }));
        }
        shapes
    }

    /// Triangles between the circle and a regular polygon around it, whose sides touch the circle at whole multiples
    /// of its angle. `cut` is where the first corner of a square ends instead.
    fn around(&self, sides: u32, cut: Option<Decimal>) -> Vec<Shape> {
        let half = std::f64::consts::PI / f64::from(sides);
        let corner = |number: i64| {
            let (sin, cos) = (half * (2 * number + 1) as f64).sin_cos();
            let corner = Vector([cos, 0.0, sin]).map(|value| rounded(value / half.cos()));
            Vector([corner[0], corner[1], cut.filter(|_| number == 0).unwrap_or(corner[2])])
        };
        let turn = |number, point| Shape::triangle(Colour::MAIN, [corner(number), corner(number + 1), point]);
        let mut shapes = Vec::new();
        let mut number = 0;
        for step in 0..i64::from(self.segments) {
            // The polygon turns where one of its sides touches the circle, which can be in the middle of an edge. Then
            // the nearer end of the edge fills the turn.
            let (middle, end) = ((2 * step + 1) * i64::from(sides), 2 * (step + 1) * i64::from(sides));
            let touches = |number: i64| 2 * (number + 1) * i64::from(self.divisions);
            while touches(number) < middle {
                shapes.push(turn(number, self.at(step)));
                number += 1;
            }
            shapes.push(Shape::triangle(Colour::MAIN, [corner(number), self.at(step + 1), self.at(step)]));
            while touches(number) <= end {
                if touches(number) < end {
                    shapes.push(turn(number, self.at(step + 1)));
                }
                number += 1;
            }
        }
        shapes
    }

    fn torus(&self, torus: &Torus) -> Vec<Shape> {
        let of_major = |value: Decimal| value.over(torus.major).unwrap_or_default();
        // The point after so many edges around the torus and so many across it.
        let at = |step: i64, row: i64| {
            let across = on_circle(row, torus.across);
            let radius = of_major(torus.major + across[2] * torus.minor);
            raised(self.at(step), radius, of_major(across[0] * torus.minor))
        };
        let quarters = |count: i64| (i64::from(torus.across) * count + 2) / 4;
        let (first, last) = match torus.side {
            Side::Inside => (quarters(3), quarters(4)),
            Side::Outside => (0, quarters(1)),
            Side::Tube => (0, quarters(4)),
        };
        let (steps, rows) = (0..i64::from(self.segments), first..last);
        let cells = steps.clone().flat_map(|step| rows.clone().map(move |row| (step, row)));
        let quad = |(a, row)| [at(a, row), at(a + 1, row), at(a + 1, row + 1), at(a, row + 1)];
        let mut shapes: Vec<Shape> = cells.map(|cell| Shape::quad(Colour::MAIN, quad(cell))).collect();

        // Lines around the torus. Where the surface ends, a control point goes on straight up or straight outwards.
        let level = |point: Point, height: Point| Vector([point[0], height[1], point[2]]);
        for step in steps.clone() {
            for row in first + i64::from(torus.side == Side::Tube)..=last {
                let (here, before, after) = (at(step + 1, row), at(step + 1, row - 1), at(step + 1, row + 1));
                let controls = match torus.side {
                    Side::Inside if row == first => [level(here, before), after],
                    Side::Inside if row == last => [before, level(after, here)],
                    Side::Outside if row == first => [level(before, here), after],
                    Side::Outside if row == last => [before, level(here, after)],
                    _ => [before, after],
                };
                shapes.push(Shape::conditional(Colour::EDGE, [here, at(step, row)], controls));
            }
        }
        // Lines across it.
        for step in i64::from(self.is_closed())..=steps.end {
            for row in rows.clone() {
                let (here, mut before, mut after) = (at(step, row), at(step - 1, row), at(step + 1, row));
                if !self.is_closed() && step == 0 {
                    before = Vector([here[0], here[1], -after[2]]);
                } else if !self.is_closed() && step == steps.end {
                    after = here + Vector([-here[2], Decimal::ZERO, here[0]]);
                }
                shapes.push(Shape::conditional(Colour::EDGE, [here, at(step, row + 1)], [before, after]));
            }
        }
        shapes
    }

    /// An eighth of a ball, divided like a triangle whose sides have as many edges as a quarter of the circle.
    fn sphere(&self) -> Vec<Shape> {
        let edges = self.divisions as usize / 4;
        let side = |edge: usize| 1.0 / ((std::f64::consts::TAU / f64::from(self.divisions) * edge as f64).tan() + 1.0);
        let y = |edge| Vector([side(edge), 0.0, 1.0 - side(edge)]);
        let z = |edge| Vector([1.0 - side(edge), side(edge), 0.0]);
        let x = |edge| Vector([0.0, 1.0 - side(edge), side(edge)]);
        let at = |i: usize, j: usize| {
            let point = if i + j == edges {
                x(j)
            } else if i == 0 {
                z(edges - j)
            } else if j == 0 {
                y(i)
            } else {
                y(i) + x(edges - i) + z(edges - j) + x(j) + y(i + j) + z(edges - i - j) - x(0) - y(0) - z(0)
            };
            Vector::to(point.unit().unwrap_or_default())
        };
        let mut shapes = Vec::new();
        let mut lines = Vec::new();
        let [ax, ay, az]: [Point; 3] = Vector::AXES;
        for j in 0..edges {
            for i in 0..edges - j {
                let (a, b, c) = (at(i, j), at(i, j + 1), at(i + 1, j));
                let is_last = i + j + 1 == edges;
                shapes.push(Shape::triangle(Colour::MAIN, [a, b, c]));
                if !is_last {
                    shapes.push(Shape::triangle(Colour::MAIN, [b, at(i + 1, j + 1), c]));
                }
                let before = if i > 0 { at(i - 1, j + 1) } else { a - az };
                let beside = if is_last { b - ax } else { at(i + 1, j + 1) };
                let below = if j > 0 { at(i + 1, j - 1) } else { a - ay };
                lines.push(Shape::conditional(Colour::EDGE, [a, b], [before, c]));
                lines.push(Shape::conditional(Colour::EDGE, [b, c], [a, beside]));
                lines.push(Shape::conditional(Colour::EDGE, [a, c], [b, below]));
            }
        }
        shapes.extend(lines);
        shapes
    }

    /// The edges it has and those of a full circle, as short as names of files have them.
    fn fraction(&self) -> [u32; 2] {
        let fraction = if self.form == Form::Sphere { [1, 8] } else { [self.segments, self.divisions] };
        match reduced(fraction) {
            Some([_, 1]) => [4, 4],
            Some([1, 2]) => [2, 4],
            Some(fraction) => fraction,
            None => [self.segments, self.divisions],
        }
    }

    /// How much of a circle it has.
    fn part(&self) -> Decimal {
        let [upper, lower] = self.fraction().map(|number| self.count(number));
        upper.over(lower).unwrap_or_default()
    }

    /// The name other files refer to it by, with the folder for all numbers of edges but 16.
    pub fn name(&self) -> String {
        let [upper, lower] = self.fraction();
        let sizes = |band: &Band| match short(band.width) {
            width if width == "1" => short(band.size),
            width => format!("{}w{width}", short(band.size)),
        };
        let kind = match &self.form {
            Form::Circle => "edge",
            Form::Disc => "disc",
            Form::NegativeDisc => "ndis",
            Form::TruncatedNegativeDisc => "tndis",
            Form::Tangent => "tang",
            Form::Chord => "chrd",
            Form::Ring(band) => &format!("ring{}", sizes(band)),
            Form::Cone(band) => &format!("con{}", sizes(band)),
            Form::Cylinder => "cyli",
            Form::PlainCylinder => "cyli2",
            Form::SlopedCylinder => "cyls",
            Form::ConvexSlopedCylinder => "cyls2",
            Form::HelicalCylinder => "cylh",
            Form::HelicalEdge => "edgh",
            Form::Sphere => "sphe",
            Form::Torus(_) => "",
        };
        let name = match &self.form {
            Form::Torus(torus) => {
                let first = if torus.minor < torus.major { "t" } else { "r" };
                let mixed = if self.is_mixed() { "m" } else { "" };
                let sweep = match [upper, lower] {
                    [4, 4] => "01".to_owned(),
                    [2, 4] => "02".to_owned(),
                    [1, lower] if lower < 100 => format!("{lower:02}"),
                    [upper, lower] => format!("{upper}-{lower}"),
                };
                let side = match torus.side {
                    Side::Inside => "i",
                    Side::Outside => "o",
                    Side::Tube => "q",
                };
                let ratio = match long(torus.ratio()) {
                    ratio if ratio == "1.0000" => "unit".to_owned(),
                    ratio => ratio.trim_start_matches('0').chars().filter(char::is_ascii_digit).take(4).collect(),
                };
                format!("{first}{mixed}{sweep}{side}{ratio}")
            }
            _ => format!("{upper}-{lower}{kind}"),
        };
        let folder = if self.divisions == 16 { String::new() } else { format!("{}\\", self.divisions) };
        format!("{folder}{name}.dat")
    }

    /// Whether the cross section of a torus is finer or coarser than the torus.
    fn is_mixed(&self) -> bool {
        matches!(self.form, Form::Torus(torus) if torus.across != self.divisions)
    }

    /// The first line of its file.
    pub fn title(&self) -> String {
        let part = with_places(self.part(), 1);
        let band = |kind: &str, band: &Band| {
            let width = if short(band.width) == "1" { String::new() } else { format!(" Width {}", short(band.width)) };
            format!("{kind} {:>2} x {part}{width}", short(band.size))
        };
        let title = match &self.form {
            Form::Circle => format!("Circle {part}"),
            Form::Disc => format!("Disc {part}"),
            Form::NegativeDisc => format!("Disc Negative {part}"),
            Form::TruncatedNegativeDisc => format!("Disc Negative Truncated {part}"),
            Form::Tangent => format!("Disc Negative Tangent {part}"),
            Form::Chord => format!("Chord {part}"),
            Form::Ring(sizes) => band("Ring", sizes),
            Form::Cone(sizes) => band("Cone", sizes),
            Form::Cylinder => format!("Cylinder {part}"),
            Form::PlainCylinder => format!("Cylinder {part}  without Conditional Lines"),
            Form::SlopedCylinder => format!("Cylinder Sloped {part}"),
            Form::ConvexSlopedCylinder => format!("Cylinder Sloped {part} Convex"),
            Form::HelicalCylinder => format!("Cylinder Helical {part}"),
            Form::HelicalEdge => format!("Cylinder Helical Edge {part}"),
            Form::Sphere => format!("Sphere {part}"),
            Form::Torus(torus) => {
                let side = match torus.side {
                    Side::Inside => "Inside",
                    Side::Outside => "Outside",
                    Side::Tube => "Tube",
                };
                let part = if self.is_mixed() { long(self.part()) } else { part };
                format!("Torus {side}  1 x {} x {part}", long(torus.ratio()))
            }
        };
        let detail = match self.divisions {
            _ if self.is_mixed() => "Mixed-Mode ",
            ..16 => "Lo-Res ",
            16 => "",
            _ => "Hi-Res ",
        };
        format!("{detail}{title}")
    }

    /// Whether the official library takes primitives like this one.
    pub fn is_official(&self) -> bool {
        let fits = match self.form {
            Form::Ring(band) | Form::Cone(band) => band.width == Decimal::ONE && band.size.round_places(0) == band.size,
            Form::Torus(_) => self.divisions.is_multiple_of(self.segments),
            Form::TruncatedNegativeDisc => self.divisions >= 4 * self.segments,
            _ => true,
        };
        fits && !self.clockwise && matches!(self.divisions, 16 | 48)
    }

    /// The text of its file. Without an author it names the generator.
    pub fn file(&self, author: Option<&str>) -> String {
        let kind = if self.divisions == 16 { String::new() } else { format!("{}_", self.divisions) };
        let mut lines = vec![
            format!("0 {}", self.title()),
            format!("0 Name: {}", self.name()),
            format!("0 Author: {}", author.unwrap_or("Primitive Generator 2")),
            format!("0 !LDRAW_ORG Unofficial_{kind}Primitive"),
            "0 !LICENSE Licensed under CC BY 4.0 : see CAreadme.txt".to_owned(),
            String::new(),
            format!("0 BFC CERTIFY {}", if self.clockwise { "CW" } else { "CCW" }),
            String::new(),
        ];
        if let Form::Torus(torus) = &self.form {
            let ratio = long(torus.ratio());
            let part = if self.is_closed() { "1.00".to_owned() } else { short(self.part()) };
            lines.extend([
                format!("{MAJOR}{}", with_places(torus.major, 1)),
                format!("{MINOR}{}", with_places(torus.minor, 1)),
                format!("{SWEEP}{}/{} = {part}", self.segments, self.divisions),
                "0 // 1 9 0 0 0 1 0 0 0 1 0 0 0 1 4-4edge.dat".to_owned(),
                format!("0 // 1 12 1 0 0 {ratio} 0 0 0 0 {ratio} 0 1 0 4-4edge.dat"),
                String::new(),
            ]);
        }
        let shapes = self.shapes();
        let surfaces = shapes.iter().position(|shape| shape.kind() == ShapeKind::Conditional).unwrap_or(shapes.len());
        lines.extend(shapes[..surfaces].iter().map(ToString::to_string));
        if surfaces < shapes.len() && self.form != Form::Sphere {
            lines.push("0 // conditional lines".to_owned());
        }
        lines.extend(shapes[surfaces..].iter().map(ToString::to_string));
        lines.push("0 // Build by LDPartEditor (PrimGen 2.X)".to_owned());
        lines.join("\n")
    }
}

impl Torus {
    fn ratio(&self) -> Decimal {
        self.minor.over(self.major).unwrap_or_default()
    }
}

/// Gives a control point from a neighbour on the circle and the number of the line.
type Side3<'a> = &'a dyn Fn(Point, i64) -> Point;

/// The comments that hold the sizes of a torus.
const MAJOR: &str = "0 // Major Radius: ";
const MINOR: &str = "0 // Tube(Minor) Radius: ";
const SWEEP: &str = "0 // Segments(Sweep): ";

/// The point after so many of the edges of a full circle with radius 1, from x to z. All primitives take its
/// coordinates with 4 places and multiply them with their radius, so that they fit together.
pub fn on_circle(step: i64, edges: u32) -> Point {
    let (sin, cos) = (std::f64::consts::TAU / f64::from(edges) * step as f64).sin_cos();
    Vector([cos, 0.0, sin]).map(rounded)
}

fn rounded(value: f64) -> Decimal {
    Decimal::from_f64(value).round_places(4)
}

/// A point of the circle with radius 1 at another radius and height.
fn raised(point: Point, radius: Decimal, height: Decimal) -> Point {
    Vector([point[0] * radius, height, point[2] * radius])
}

/// The shape without corners that are at the same place, such as those at the tip of a cone.
fn whole(shape: Shape) -> Option<Shape> {
    if !shape.kind().is_face() {
        return (shape.points()[0] != shape.points()[1]).then_some(shape);
    }
    let mut corners: Vec<Point> = Vec::new();
    for corner in shape.points() {
        if !corners.contains(corner) {
            corners.push(*corner);
        }
    }
    let kind = if corners.len() == 3 { ShapeKind::Triangle } else { shape.kind() };
    Shape::new(kind, shape.colour, &corners)
}

/// A number with exactly 4 places.
fn long(value: Decimal) -> String {
    format!("{:.4}", value.round_places(4).to_f64())
}

/// A number with 4 places without zeros at its end.
fn short(value: Decimal) -> String {
    long(value).trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The same, but with at least so many places.
fn with_places(value: Decimal, least: usize) -> String {
    let text = short(value);
    if text.contains('.') { text } else { format!("{text}.{:0<least$}", "") }
}

/// A fraction with the smallest numbers, or nothing if one of them is 0.
fn reduced([upper, lower]: [u32; 2]) -> Option<[u32; 2]> {
    let (mut a, mut b) = (upper, lower);
    while b > 0 {
        (a, b) = (b, a % b);
    }
    (upper > 0 && lower > 0).then(|| [upper.min(lower) / a, lower / a])
}

/// The form and the part of the circle that the name of a file says, without folder and ending.
fn named(name: &str) -> Option<(Form, [u32; 2])> {
    let (upper, rest) = name.split_once('-')?;
    let kind = rest.trim_start_matches(|character: char| character.is_ascii_digit());
    let fraction = [upper.parse().ok()?, rest[..rest.len() - kind.len()].parse().ok()?];
    let number = |text: &str| -> Option<Decimal> {
        text.chars().all(|character| character.is_ascii_digit() || character == '.').then(|| text.parse().ok())?
    };
    let band = |sizes: &str| {
        let (size, width) = sizes.split_once('w').unwrap_or((sizes, "1"));
        Some(Band { size: number(size)?, width: number(width)? })
    };
    let form = match kind {
        "edge" => Form::Circle,
        "disc" => Form::Disc,
        "ndis" => Form::NegativeDisc,
        "tndis" => Form::TruncatedNegativeDisc,
        "tang" => Form::Tangent,
        "chrd" => Form::Chord,
        "cyli" => Form::Cylinder,
        "cyli2" => Form::PlainCylinder,
        "cyls" => Form::SlopedCylinder,
        "cyls2" => Form::ConvexSlopedCylinder,
        "cylh" => Form::HelicalCylinder,
        "edgh" => Form::HelicalEdge,
        "sphe" if reduced(fraction) == Some([1, 8]) => Form::Sphere,
        _ => match kind.strip_prefix("con") {
            Some(sizes) => Form::Cone(band(sizes)?),
            // Old names are shorter, as they had to have 8 characters.
            None => Form::Ring(["ring", "rin", "ri"].iter().find_map(|word| band(kind.strip_prefix(word)?))?),
        },
    };
    Some((form, fraction))
}

/// The torus that a file holds, by its name and the comments with its sizes.
fn torus_in(name: &str, file: &Document, quality: Quality) -> Option<(Form, [u32; 2])> {
    let rest = name.strip_prefix(['t', 'r'])?;
    let rest = rest.strip_prefix('m').unwrap_or(rest);
    let rest = rest.trim_start_matches(|character: char| character.is_ascii_digit() || character == '-');
    let side = match rest.chars().next()? {
        'i' => Side::Inside,
        'o' => Side::Outside,
        'q' => Side::Tube,
        _ => return None,
    };
    let ratio = &rest[1..];
    if ratio != "unit" && !(ratio.len() == 4 && ratio.chars().all(|character| character.is_ascii_digit())) {
        return None;
    }
    let comment = |start: &str| file.lines().find_map(|line| line.text().strip_prefix(start));
    let [major, minor] = [comment(MAJOR)?.trim().parse().ok()?, comment(MINOR)?.trim().parse().ok()?];
    let (segments, divisions) = comment(SWEEP)?.split('=').next()?.trim().split_once('/')?;
    let torus = Torus { side, across: quality.edges(), major, minor };
    Some((Form::Torus(torus), [segments.trim().parse().ok()?, divisions.trim().parse().ok()?]))
}
