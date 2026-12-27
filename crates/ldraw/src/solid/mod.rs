//! `0 !LPE CSG_…`: solid bodies in the lines of a part, and what they look like.

mod compile;
mod sweep;

pub use compile::{Compiled, Detail, Origin, compile};
pub use sweep::{SweepFault, swept};

use std::fmt;

use decimal::Decimal;
use mesh::Placement;

use crate::Colour;
use crate::meaning::Written;

/// `0 !LPE CSG_…`: one step in calculating with solid bodies. Names are known inside the file only.
#[derive(Clone, Debug, PartialEq)]
pub enum Solid {
    /// Makes a body.
    Body {
        /// What it looks like before it is placed.
        form: Form,
        /// What it is called from here on.
        name: String,
        /// Its colour.
        colour: Colour,
        /// Where it is put.
        placement: Placement<Decimal>,
    },
    /// Makes a moved copy of a body.
    Copy {
        /// The body to copy.
        source: String,
        /// What the copy is called.
        name: String,
        /// Replaces the main colour in the copy.
        colour: Colour,
        /// Where it is put. In the line, rows and columns of its matrix are swapped.
        placement: Placement<Decimal>,
    },
    /// Makes a body from two others.
    Combine {
        /// How.
        operation: Operation,
        /// The first and the second body.
        sources: [String; 2],
        /// What the result is called.
        name: String,
    },
    /// Shows a body.
    Compile(String),
    /// Changes how the following bodies are calculated.
    Setting(Setting),
}

/// What a body looks like before it is placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// A box from -1 to 1 on all axes.
    Cuboid,
    /// A ball of radius 1 made of eight curved triangles.
    Ellipsoid,
    /// A ball of radius 1 made of rings.
    RingedEllipsoid,
    /// A flat square from -1 to 1.
    Quad,
    /// A closed tube of radius 1 from y = 0 to 1.
    Cylinder,
    /// A flat disc of radius 1.
    Circle,
    /// A cone with its tip at the origin and radius 1 at y = 1.
    Cone,
    /// The surfaces in the lines that follow.
    Mesh,
    /// The lines that follow, run through the path tool.
    Extrusion,
}

/// How two bodies become one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// Both together.
    Union,
    /// The first without the second.
    Difference,
    /// Where both are.
    Intersection,
}

/// Something that applies to the bodies that follow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Setting {
    /// Segments of a full circle, 1 to 48.
    Quality(u8),
    /// How close to a plane a point counts as on it, in thousandths of a unit.
    PlaneDistance(f64),
    /// How close to an edge a vertex counts as on it, in thousandths of a unit.
    GapDistance(f64),
    /// How straight neighbouring edges must be to become one, as the cosine of the angle.
    Straightness(f64),
    /// How close vertices are joined, in thousandths of a unit.
    JoinDistance(f64),
    /// Leaves the triangles as they come from the calculation.
    Raw,
    /// How lines are extruded.
    Extrusion(Extrusion),
}

/// How lines are extruded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extrusion {
    /// The longest piece.
    pub segment_length: Decimal,
    /// How many steps lead from the first path to the second.
    pub transitions: u32,
    /// 1 is even, 10 like an S, 100 abrupt.
    pub curve: Decimal,
    /// Where the middle of the curve is, 0 to 1.
    pub centre: Decimal,
    /// Turn around the first path in degrees.
    pub rotation: Decimal,
    /// Whether sharp corners are evened out.
    pub compensated: bool,
    /// Whether the front is inside.
    pub inverted: bool,
}

impl Default for Extrusion {
    fn default() -> Self {
        Self {
            segment_length: Decimal::new(100_000, 0),
            transitions: 1,
            curve: Decimal::new(10, 0),
            centre: Decimal::new(5, 1),
            rotation: Decimal::ZERO,
            compensated: false,
            inverted: false,
        }
    }
}

impl Form {
    const ALL: [(Self, &'static str); 9] = [
        (Self::Cuboid, "CUBOID"),
        (Self::RingedEllipsoid, "ELLIPSOID2"),
        (Self::Ellipsoid, "ELLIPSOID"),
        (Self::Quad, "QUAD"),
        (Self::Cylinder, "CYLINDER"),
        (Self::Mesh, "MESH"),
        (Self::Cone, "CONE"),
        (Self::Circle, "CIRCLE"),
        (Self::Extrusion, "EXTRUDE"),
    ];

    fn word(self) -> &'static str {
        Self::ALL.iter().find(|(form, _)| *form == self).map_or("", |(_, word)| word)
    }
}

impl Operation {
    const ALL: [(Self, &'static str); 3] =
        [(Self::Union, "UNION"), (Self::Difference, "DIFFERENCE"), (Self::Intersection, "INTERSECTION")];
}

impl Solid {
    /// Where the line puts its body, to change it. Nothing for lines that don't put one anywhere.
    pub const fn placement_mut(&mut self) -> Option<&mut Placement<Decimal>> {
        match self {
            Self::Body { placement, .. } | Self::Copy { placement, .. } => Some(placement),
            _ => None,
        }
    }

    /// The colour that the line gives its body, to change it. Nothing for lines that don't give one.
    pub const fn colour_mut(&mut self) -> Option<&mut Colour> {
        match self {
            Self::Body { colour, .. } | Self::Copy { colour, .. } => Some(colour),
            _ => None,
        }
    }

    /// Reads the words after `0 !LPE CSG_`. Commands are known by their beginning; a wrong line says nothing.
    pub(crate) fn parse(words: &[&str], number: impl Fn(&str) -> Option<Decimal>) -> Option<Self> {
        let (command, rest) = words.split_first()?;
        let value = || {
            let [text] = rest else { return None };
            number(text).map(Decimal::to_f64)
        };
        let begins = |word: &str| command.starts_with(word);
        if let Some((operation, _)) = Operation::ALL.iter().find(|(_, word)| begins(word)) {
            let [a, b, name] = rest else { return None };
            let sources = [a, b].map(|name| (*name).to_owned());
            return Some(Self::Combine { operation: *operation, sources, name: (*name).to_owned() });
        }
        if let Some((form, _)) = Form::ALL.iter().find(|(_, word)| begins(word)) {
            let [name, colour, numbers @ ..] = rest else { return None };
            let (colour, placement) = placed(colour, numbers, &number)?;
            return Some(Self::Body { form: *form, name: (*name).to_owned(), colour, placement });
        }
        let setting = if begins("TRANSFORM") {
            let [source, name, colour, numbers @ ..] = rest else { return None };
            let (colour, mut placement) = placed(colour, numbers, &number)?;
            placement.matrix = placement.matrix.transposed();
            return Some(Self::Copy { source: (*source).to_owned(), name: (*name).to_owned(), colour, placement });
        } else if begins("COMPILE") {
            let [name] = rest else { return None };
            return Some(Self::Compile((*name).to_owned()));
        } else if begins("QUALITY") {
            let [text] = rest else { return None };
            Setting::Quality(text.parse().ok().filter(|quality| (1..=48).contains(quality)).unwrap_or(16))
        } else if begins("EPSILON") {
            Setting::PlaneDistance(value().filter(|value| *value > 0.0).unwrap_or(1e-6))
        } else if begins("TJUNCTION_EPSILON") {
            Setting::GapDistance(value().filter(|value| *value > 0.0)?)
        } else if begins("EDGE_COLLAPSE_EPSILON") {
            Setting::Straightness(value().filter(|value| *value > 0.0 && *value <= 1.0)?)
        } else if begins("UNIFY_EPSILON") {
            Setting::JoinDistance(value().filter(|value| (0.0..=10.0).contains(value))?)
        } else if begins("DONT_OPTIMIZE") || begins("DONT_OPTIMISE") {
            Setting::Raw
        } else if begins("EXT_CFG") {
            Setting::Extrusion(extrusion(rest, &number).unwrap_or_default())
        } else {
            return None;
        };
        Some(Self::Setting(setting))
    }
}

fn placed(
    colour: &str,
    numbers: &[&str],
    number: &impl Fn(&str) -> Option<Decimal>,
) -> Option<(Colour, Placement<Decimal>)> {
    let placement = crate::parse::placement(numbers, number)?;
    let flat = placement.matrix.map(Decimal::to_f32).determinant().abs() < crate::parse::FLATTENED;
    (!flat).then(|| (Colour::parse(colour).unwrap_or(Colour::MAIN), placement))
}

/// `seg_len= 100000 no_of_tr= 1 curve= 10 center= .5 rot= 0 comp= false invert= false`; only the values count.
fn extrusion(words: &[&str], number: &impl Fn(&str) -> Option<Decimal>) -> Option<Extrusion> {
    let [_, length, _, transitions, _, curve, _, centre, _, rotation, _, compensated, _, inverted] = words else {
        return None;
    };
    Some(Extrusion {
        segment_length: number(length)?,
        transitions: transitions.parse().ok()?,
        curve: number(curve)?,
        centre: number(centre)?,
        rotation: number(rotation)?,
        compensated: compensated.eq_ignore_ascii_case("true"),
        inverted: inverted.eq_ignore_ascii_case("true"),
    })
}

impl fmt::Display for Solid {
    /// The line that says this.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("0 !LPE CSG_")?;
        match self {
            Self::Body { form, name, colour, placement } => {
                write!(f, "{} {name} {colour}{}", form.word(), Written(placement))
            }
            Self::Copy { source, name, colour, placement } => {
                let written = Placement { matrix: placement.matrix.transposed(), ..*placement };
                write!(f, "TRANSFORM {source} {name} {colour}{}", Written(&written))
            }
            Self::Combine { operation, sources: [a, b], name } => {
                let word = Operation::ALL.iter().find(|(other, _)| other == operation).map_or("", |(_, word)| word);
                write!(f, "{word} {a} {b} {name}")
            }
            Self::Compile(name) => write!(f, "COMPILE {name}"),
            Self::Setting(setting) => setting.fmt(f),
        }
    }
}

impl fmt::Display for Setting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Quality(value) => write!(f, "QUALITY {value}"),
            Self::PlaneDistance(value) => write!(f, "EPSILON {value}"),
            Self::GapDistance(value) => write!(f, "TJUNCTION_EPSILON {value}"),
            Self::Straightness(value) => write!(f, "EDGE_COLLAPSE_EPSILON {value}"),
            Self::JoinDistance(value) => write!(f, "UNIFY_EPSILON {value}"),
            Self::Raw => f.write_str("DONT_OPTIMISE"),
            Self::Extrusion(Extrusion {
                segment_length,
                transitions,
                curve,
                centre,
                rotation,
                compensated,
                inverted,
            }) => write!(
                f,
                "EXT_CFG seg_len= {segment_length} no_of_tr= {transitions} curve= {curve} center= {centre} \
                 rot= {rotation} comp= {compensated} invert= {inverted}"
            ),
        }
    }
}
