mod stack;

use decimal::Decimal;
use ldraw::primitive::{Band, Form, Primitive};
use ldraw::{Colour, Document, Found, Meaning, Reference, Shape};
use mesh::{Matrix, Placement, Vector};

use crate::primitive::{Part, added, made};
use crate::settings::{Kind, Unit, WrongSetting, choice, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section};
use stack::stack;

choice! {
    /// What fills the space between two radii.
    pub enum Slope {
        /// Something flat.
        Ring = "ring", "Rings";
        /// Something that gets wider with its height.
        Cone = "cone", "Cones";
    }
}

choice! {
    /// Which primitives may be used.
    pub enum Allowed {
        /// The ones that the library has.
        Existing = "existing", "The ones in the library";
        /// All sizes, even if somebody has to make them first.
        Any = "any", "All sizes";
    }
}

choice! {
    /// What happens if no primitives fit.
    pub enum Otherwise {
        /// The same shape is made from surfaces.
        Surfaces = "surfaces", "Make the shape from surfaces";
        /// Nothing.
        Nothing = "nothing", "Do nothing";
    }
}

const RADIUS: Kind = Kind::Number { least: Decimal::ZERO, most: Decimal::new(10000, 0), unit: Unit::Length };
const HEIGHT: Kind = Kind::Number { least: Decimal::new(1, 4), most: Decimal::new(10000, 0), unit: Unit::Length };
/// The sizes that names of primitives have room for.
const SIZES: std::ops::RangeInclusive<u32> = 1..=99;

settings! {
    /// Fills the space between two radii with as few primitives as possible.
    pub struct RingsAndCones {
        /// Flat or not.
        slope: Slope = Slope::Ring, "Fill with", Slope::KIND, "";
        /// One radius.
        radius1: Decimal = Decimal::ONE, "First radius", RADIUS, "With 0 there is no hole.";
        /// The other radius.
        radius2: Decimal = Decimal::new(10, 0), "Second radius", RADIUS, "";
        /// From the smaller to the larger radius.
        height: Decimal = Decimal::ONE, "Height", HEIGHT, "", when "slope" = ["cone"];
        /// Whether a circle has 48 edges.
        fine: bool = false, "High resolution", Kind::Switch, "A circle has 48 edges instead of 16.";
        /// How much of the circle.
        part: Part = Part::Whole, "Part of the circle", Part::KIND, "";
        /// How many of the edges.
        segments: u32 = 4, "Edges of this part", Kind::Whole { least: 1, most: 48 }, "", when "part" = ["own"];
        /// Which primitives.
        allowed: Allowed = Allowed::Existing, "Use", Allowed::KIND, "";
        /// What if there are none.
        otherwise: Otherwise = Otherwise::Surfaces, "If nothing fits", Otherwise::KIND, "";
    }
}

/// Places of the numbers in references.
const PLACES: i32 = 8;

impl RingsAndCones {
    fn primitive(&self, size: Decimal, width: Decimal) -> Result<Primitive, WrongSetting> {
        let form = match self.slope {
            Slope::Ring if size.is_zero() => Form::Disc,
            Slope::Ring => Form::Ring(Band { size, width }),
            Slope::Cone => Form::Cone(Band { size, width }),
        };
        let divisions = if self.fine { 48 } else { 16 };
        let segments = self.part.edges(divisions, self.segments);
        Primitive::new(form, divisions, segments, false).ok_or_else(|| WrongSetting { id: "segments".into() })
    }

    /// Where a primitive goes that reaches from one height to another. Cones are upside down, as they get narrower with
    /// their height. The original also turns rings over, but no discs.
    fn placement(&self, form: &Form, scale: Decimal, [start, end]: [Decimal; 2]) -> Placement<Decimal> {
        let (height, end) = match form {
            Form::Disc => (Decimal::ONE, Decimal::ZERO),
            Form::Cone(_) => (start - end, end),
            _ => (-Decimal::ONE, Decimal::ZERO),
        };
        Placement {
            matrix: Matrix::scale(Vector([scale, height, scale])),
            offset: Vector([Decimal::ZERO, end, Decimal::ZERO]),
        }
    }

    fn reference(&self, primitive: &Primitive, scale: Decimal, heights: [Decimal; 2]) -> String {
        let placement = self.placement(primitive.form(), scale, heights);
        Reference { colour: Colour::MAIN, placement, name: primitive.name() }.to_string()
    }

    /// The lines that fill the space with primitives, and how much too large they are. Nothing if none fit.
    fn primitives(&self, input: &Input<'_>, from: Decimal, to: Decimal) -> Result<Option<(Vec<String>, f64)>, Refusal> {
        let exists = |primitive: &Primitive| !matches!(input.library.find(&primitive.name()), Found::Missing);
        let sized = |size: u32| self.primitive(Decimal::new(size.into(), 0), Decimal::ONE);
        let mut lines = Vec::new();
        let mut deviation = 0.0;
        if from.is_zero() {
            let primitive = sized(0)?;
            if exists(&primitive) {
                lines.push(self.reference(&primitive, to, [Decimal::ZERO, self.height]));
            }
        } else {
            let mut sizes = Vec::new();
            for size in SIZES {
                if self.allowed == Allowed::Any || exists(&sized(size)?) {
                    sizes.push(size);
                }
            }
            let from = from.to_f64();
            let Some(stack) = stack(&sizes, from, to.to_f64()) else { return Ok(None) };
            deviation = stack.deviation;
            let whole = to.to_f64() + deviation - from;
            let mut start = Decimal::ZERO;
            for (size, scale) in stack.pieces {
                let reached = (scale * f64::from(size + 1) - from) / whole;
                let end = (Decimal::from_f64(reached) * self.height).round_places(PLACES);
                let scale = Decimal::from_f64(scale).round_places(PLACES);
                lines.push(self.reference(&sized(size)?, scale, [start, end]));
                start = end;
            }
        }
        // A line has no room for the scale or the height of a primitive that is far too thin.
        let written = Document::parse(&lines.join("\n"));
        let fits = !lines.is_empty() && written.lines().all(|line| matches!(line.meaning(), Meaning::Reference(_)));
        Ok(fits.then_some((lines, deviation)))
    }

    /// The same shape from surfaces. They are where the primitives would be and face the same way.
    fn surfaces(&self, from: Decimal, to: Decimal) -> Result<Vec<Shape>, WrongSetting> {
        let primitive = self.primitive(from, to - from)?;
        let scale = if *primitive.form() == Form::Disc { to } else { Decimal::ONE };
        let placement = self.placement(primitive.form(), scale, [Decimal::ZERO, self.height]);
        let is_mirrored = placement.matrix.determinant().is_negative();
        let place = |shape: Shape| {
            let shape = shape.map(|point| placement * point);
            if is_mirrored { shape.flipped() } else { shape }
        };
        Ok(primitive.exact_shapes().into_iter().map(place).collect())
    }
}

impl Operation for RingsAndCones {
    const ID: &'static str = "rings-and-cones";
    const TITLE: &'static str = "Rings and cones";
    const SECTION: Section = Section::Make;
    const FORMERLY: &'static [&'static str] = &[];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let (from, to) = (self.radius1.min(self.radius2), self.radius1.max(self.radius2));
        if from == to {
            return Err(Refusal::Impossible("Both radii are the same".into()));
        }
        let Some((lines, deviation)) = self.primitives(input, from, to)? else {
            return match self.otherwise {
                Otherwise::Surfaces => Ok(made(input.place, Vec::new(), &self.surfaces(from, to)?)),
                Otherwise::Nothing => {
                    Err(Refusal::Impossible("Found no primitives that fit between these radii".into()))
                }
            };
        };
        let words = ["primitive", "primitives"].map(|word| match format!("{deviation:.4}") {
            deviation if deviation == "0.0000" => word.into(),
            deviation => format!("{word} with {deviation} deviation").into(),
        });
        let count = Count { number: lines.len(), words };
        Ok(added(input.place, lines, vec![count]))
    }
}
