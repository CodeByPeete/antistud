use std::collections::HashSet;

use decimal::Decimal;
use ldraw::primitive::{Band, Form, Primitive, Side, Torus};
use ldraw::{Change, Document, Drawn, Edit, Place, Shape, ShapeKind};

use crate::settings::{Kind, Unit, WrongSetting, choice, settings};
use crate::tool::{Count, Input, NewFile, Operation, Output, Refusal, Section, Select};

choice! {
    /// What a primitive looks like.
    pub enum Look {
        /// Edges around a circle.
        Circle = "circle", "Circle";
        /// Between two circles in a plane.
        Ring = "ring", "Ring";
        /// Between two circles at different heights.
        Cone = "cone", "Cone";
        /// A ring with a round cross section.
        Torus = "torus", "Torus";
        /// A tube.
        Cylinder = "cylinder", "Cylinder";
        /// A tube without conditional lines.
        PlainCylinder = "plain-cylinder", "Cylinder without conditional lines";
        /// A tube cut by a slope.
        SlopedCylinder = "sloped-cylinder", "Cylinder, sloped";
        /// The piece that the slope cuts off.
        ConvexSlopedCylinder = "convex-sloped-cylinder", "Cylinder, sloped the other way";
        /// A tube that gets higher all around.
        HelicalCylinder = "helical-cylinder", "Cylinder, helical";
        /// The edge of that.
        HelicalEdge = "helical-edge", "Edge of a helical cylinder";
        /// A filled circle.
        Disc = "disc", "Disc";
        /// The square around a disc without the disc.
        NegativeDisc = "negative-disc", "Disc negative";
        /// The same, cut off at the end of the disc.
        TruncatedNegativeDisc = "truncated-negative-disc", "Disc negative, truncated";
        /// A disc cut by a line.
        Chord = "chord", "Chord";
        /// A polygon with 16 sides around a disc without the disc.
        Tangent = "tangent", "Disc negative, tangent";
        /// An eighth of a ball.
        Sphere = "sphere", "Eighth of a sphere";
    }
}

choice! {
    /// How many edges a full circle has.
    pub enum Detail {
        /// 8, for studs seen from far away.
        Low = "8", "8, low";
        /// 16, the usual number.
        Normal = "16", "16, normal";
        /// 48, for large and transparent parts.
        High = "48", "48, high";
        /// Any other number.
        Own = "own", "Other";
    }
}

choice! {
    /// How much of the circle is made.
    pub enum Part {
        /// A quarter.
        Quarter = "1-4", "A quarter";
        /// A half.
        Half = "2-4", "A half";
        /// Three quarters.
        ThreeQuarters = "3-4", "Three quarters";
        /// All of it.
        Whole = "4-4", "All of it";
        /// Any number of edges.
        Own = "own", "Other";
    }
}

impl Part {
    /// How many edges it has, of a circle with so many. The last number is for any other part.
    pub(crate) const fn edges(self, divisions: u32, own: u32) -> u32 {
        match self {
            Self::Quarter => divisions / 4,
            Self::Half => divisions / 2,
            Self::ThreeQuarters => divisions * 3 / 4,
            Self::Whole => divisions,
            Self::Own => own,
        }
    }
}

choice! {
    /// Which part of a torus is made.
    pub enum TorusSide {
        /// The quarter that faces the middle.
        Inside = "inside", "Inside";
        /// The quarter that faces outwards.
        Outside = "outside", "Outside";
        /// The whole tube.
        Tube = "tube", "Whole tube";
    }
}

const EDGES: Kind = Kind::Whole { least: 3, most: 360 };
const RADIUS: Kind = Kind::Number { least: Decimal::new(1, 4), most: Decimal::new(1000, 0), unit: Unit::Length };

settings! {
    /// Makes a round primitive: circles, discs, rings, cones, cylinders, tori.
    pub struct MakePrimitive {
        /// What it looks like.
        look: Look = Look::Circle, "Shape", Look::KIND, "";
        /// Edges of a full circle.
        detail: Detail = Detail::Normal, "Edges of a full circle", Detail::KIND, "";
        /// Edges of a full circle, if it is another number.
        divisions: u32 = 16, "Number of edges", EDGES, "", when "detail" = ["own"];
        /// How much of the circle.
        part: Part = Part::Quarter, "Part of the circle", Part::KIND, "", when "look" != ["sphere"];
        /// How many of the edges.
        segments: u32 = 4, "Edges of this part", Kind::Whole { least: 1, most: 360 }, "", when "part" = ["own"];
        /// The inner radius.
        size: Decimal = Decimal::ONE, "Inner radius", RADIUS, "", when "look" = ["ring", "cone"];
        /// From the inner to the outer radius.
        width: Decimal = Decimal::ONE, "Width", RADIUS, "", when "look" = ["ring", "cone"];
        /// Which part of the tube.
        side: TorusSide = TorusSide::Outside, "Part of the tube", TorusSide::KIND, "", when "look" = ["torus"];
        /// The radius of the torus.
        major: Decimal = Decimal::TWO, "Radius", RADIUS, "From the middle to the middle of the tube.",
            when "look" = ["torus"];
        /// The radius of its tube.
        minor: Decimal = Decimal::ONE, "Radius of the tube", RADIUS, "", when "look" = ["torus"];
        /// Whether the tube has another number of edges.
        mixed: bool = false, "Other number of edges for the tube", Kind::Switch, "", when "look" = ["torus"];
        /// The edges of the tube.
        across: u32 = 16, "Edges around the tube", EDGES, "", when "mixed" = ["true"];
        /// Whether corners go clockwise.
        clockwise: bool = false, "Clockwise", Kind::Switch, "For parts whose corners go clockwise around the front.";
    }
}

impl MakePrimitive {
    /// The primitive with these settings. Its name, title, file and whether it follows the official rules come with
    /// it.
    pub fn primitive(&self) -> Result<Primitive, WrongSetting> {
        let divisions = match self.detail {
            Detail::Low => 8,
            Detail::Normal => 16,
            Detail::High => 48,
            Detail::Own => self.divisions,
        };
        let segments = if self.look == Look::Sphere { 1 } else { self.part.edges(divisions, self.segments) };
        // Names and files have 4 places.
        let [size, width, major, minor] =
            [self.size, self.width, self.major, self.minor].map(|size| size.round_places(4));
        let band = Band { size, width };
        let form = match self.look {
            Look::Circle => Form::Circle,
            Look::Ring => Form::Ring(band),
            Look::Cone => Form::Cone(band),
            Look::Torus => Form::Torus(Torus {
                side: match self.side {
                    TorusSide::Inside => Side::Inside,
                    TorusSide::Outside => Side::Outside,
                    TorusSide::Tube => Side::Tube,
                },
                across: if self.mixed { self.across } else { divisions },
                major,
                minor,
            }),
            Look::Cylinder => Form::Cylinder,
            Look::PlainCylinder => Form::PlainCylinder,
            Look::SlopedCylinder => Form::SlopedCylinder,
            Look::ConvexSlopedCylinder => Form::ConvexSlopedCylinder,
            Look::HelicalCylinder => Form::HelicalCylinder,
            Look::HelicalEdge => Form::HelicalEdge,
            Look::Disc => Form::Disc,
            Look::NegativeDisc => Form::NegativeDisc,
            Look::TruncatedNegativeDisc => Form::TruncatedNegativeDisc,
            Look::Chord => Form::Chord,
            Look::Tangent => Form::Tangent,
            Look::Sphere => Form::Sphere,
        };
        let wrong = match self.look {
            Look::Torus if (1..=divisions).contains(&segments) => "minor",
            Look::Sphere => "divisions",
            _ if self.part == Part::Own => "segments",
            _ => "divisions",
        };
        Primitive::new(form, divisions, segments, self.clockwise).ok_or_else(|| WrongSetting { id: wrong.into() })
    }
}

impl Operation for MakePrimitive {
    const ID: &'static str = "primitive";
    const TITLE: &'static str = "Primitive";
    const SECTION: Section = Section::Make;
    const FORMERLY: &'static [&'static str] = &["PrimGen2"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        if self.look == Look::Torus && self.side == TorusSide::Inside && self.major <= self.minor {
            return Err(Refusal::Impossible(
                "The inside of a torus needs a radius larger than that of its tube".into(),
            ));
        }
        let primitive = self.primitive()?;
        let file = NewFile {
            path: format!("p/{}", primitive.name().replace('\\', "/")),
            text: primitive.file(None),
            is_official: primitive.is_official(),
        };
        Ok(Output { file: Some(file), ..made(input.place, Vec::new(), &primitive.shapes()) })
    }
}

/// What a tool answers that adds these lines.
pub(crate) fn added(place: Place, lines: Vec<String>, counts: Vec<Count>) -> Output {
    Output {
        edit: Edit { changes: vec![Change::Insert(place, lines)] },
        select: Select::Added,
        counts,
        ..Output::default()
    }
}

/// What a tool answers that adds these shapes, below lines that say something about them.
pub(crate) fn made(place: Place, mut lines: Vec<String>, shapes: &[Shape]) -> Output {
    let count = |wanted: &[ShapeKind], one, several| {
        Count::new(shapes.iter().filter(|shape| wanted.contains(&shape.kind())).count(), one, several)
    };
    let mut counts = vec![
        count(&[ShapeKind::Triangle, ShapeKind::Quad], "surface", "surfaces"),
        count(&[ShapeKind::Line], "edge", "edges"),
        count(&[ShapeKind::Conditional], "conditional line", "conditional lines"),
    ];
    counts.retain(|count| count.number > 0);
    lines.extend(shapes.iter().map(ToString::to_string));
    added(place, lines, counts)
}

/// How much of a sample a text has.
#[derive(Clone, Debug, PartialEq)]
pub struct Coverage {
    /// Hundredths of the sample's lines that the text has too.
    pub percent: f64,
    /// The first line of the text that the sample doesn't have: its number from 1 and what it says.
    pub first_other: Option<(usize, String)>,
}

/// Compares the text of a primitive with a sample, both without comments and conditional lines. Nothing if the sample
/// has no other lines. How numbers are written makes no difference.
pub fn coverage(text: &Document, sample: &Document) -> Option<Coverage> {
    fn drawn(document: &Document) -> impl Iterator<Item = (usize, String)> {
        document.lines().enumerate().filter_map(|(at, line)| match Drawn::of(line.meaning())? {
            Drawn::Shape(shape) if shape.kind() == ShapeKind::Conditional => None,
            Drawn::Shape(shape) => Some((at, shape.to_string())),
            Drawn::Reference(reference) => Some((at, reference.to_string())),
            Drawn::Solid { solid, .. } => Some((at, solid.to_string())),
        })
    }
    let wanted: HashSet<String> = drawn(sample).map(|(_, line)| line).collect();
    let (same, others): (Vec<_>, Vec<_>) = drawn(text).partition(|(_, line)| wanted.contains(line));
    let found: HashSet<String> = same.into_iter().map(|(_, line)| line).collect();
    let first_other = others.first().and_then(|(at, _)| Some((at + 1, text.line_at(*at)?.text().to_owned())));
    let percent = 100.0 * found.len() as f64 / wanted.len() as f64;
    (!wanted.is_empty()).then_some(Coverage { percent, first_other })
}
