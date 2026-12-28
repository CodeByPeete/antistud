//! Everything that changes a part by itself.
//!
//! A [`Tool`] takes a part, what is selected and its settings, and answers with an [`Edit`](ldraw::Edit). It knows no
//! window, no clock and no chance, so the same input always gives the same result. [`TOOLS`] lists all of them.

pub mod adding;
mod align;
mod broken;
mod colour;
mod convert;
mod crossing;
mod cut_crossing;
mod diagonal;
mod divide;
mod draft;
mod edges;
mod extrude;
mod files;
mod flip;
mod grip;
mod halve;
mod join;
mod junctions;
pub mod measure;
mod overlaps;
mod pattern;
pub mod pivot;
mod primitive;
mod rectangles;
mod reduce;
mod rings;
mod round;
mod selection;
mod settings;
mod slant;
mod slice;
mod smooth;
mod solids;
mod sort;
mod sound;
mod subdivide;
mod sweep;
mod text;
mod tool;
mod transform;
mod triangles;
mod typing;
mod unify;
mod welding;

pub use align::{Align, Side, SnapToGrid, SpaceEvenly, Spacing};
pub use broken::RemoveBroken;
pub use colour::{RandomColours, Recolour, RemoveColours};
pub use convert::{ConvertLines, LineKind};
pub use crossing::{CrossingEdges, CrossingPoints, Meeting, Reference};
pub use cut_crossing::CutCrossing;
pub use diagonal::TurnDiagonal;
pub use divide::SplitLines;
pub use draft::Extent;
pub use edges::{AddEdges, AngleRange, Open};
pub use extrude::{Extrude, Toward};
pub use flip::Flip;
pub use grip::Grip;
pub use halve::{Front, Half, Halve};
pub use join::{JoinPoints, Target};
pub use junctions::CloseTJunctions;
pub use overlaps::{Compared, FindOverlaps};
pub use pattern::Pattern;
pub use primitive::{Coverage, Detail, Look, MakePrimitive, Part, TorusSide, coverage};
pub use rectangles::JoinRectangles;
pub use reduce::Reduce;
pub use rings::{Allowed, Otherwise, RingsAndCones, Slope};
pub use round::Round;
pub use selection::{Growth, Kinds, Reach, Scope, Selecting, Selection, keyed};
pub use settings::{Axes, Choice, Field, Kind, Meant, SettingValue, Settings, Setup, Start, Unit, When, WrongSetting};
pub use slant::Slant;
pub use slice::Slice;
pub use smooth::Smooth;
pub use solids::{Bodies, CombineSolids};
pub use sort::{Sort, reorder};
pub use subdivide::{Division, Subdivide};
pub use sweep::Sweep;
pub use text::{Background, Fonts, MakeText, Unreadable};
pub use tool::{Count, Hidden, Input, NewFile, Operation, Output, Refusal, Section, Select, Tool};
pub use transform::{Axis, AxisPair, Move, Rotate, Scale, SetCoordinates, SwapAxes, turn};
pub use triangles::SplitTriangles;
pub use typing::{Typed, direction, spherical, stepped, typed};
pub use unify::{JoinClosePoints, Onto};

/// All tools, section by section.
pub const TOOLS: &[Tool] = &[
    Tool::of::<AddEdges>(),
    Tool::of::<SplitLines>(),
    Tool::of::<ConvertLines>(),
    Tool::of::<CrossingEdges>(),
    Tool::of::<CrossingPoints>(),
    Tool::of::<JoinRectangles>(),
    Tool::of::<SplitTriangles>(),
    Tool::of::<TurnDiagonal>(),
    Tool::of::<Subdivide>(),
    Tool::of::<Smooth>(),
    Tool::of::<Flip>(),
    Tool::of::<Recolour>(),
    Tool::of::<RandomColours>(),
    Tool::of::<RemoveColours>(),
    Tool::of::<JoinClosePoints>(),
    Tool::of::<JoinPoints>(),
    Tool::of::<CloseTJunctions>(),
    Tool::of::<Reduce>(),
    Tool::of::<RemoveBroken>(),
    Tool::of::<Round>(),
    Tool::of::<Sort>(),
    Tool::of::<FindOverlaps>(),
    Tool::of::<CutCrossing>(),
    Tool::of::<Slice>(),
    Tool::of::<Halve>(),
    Tool::of::<CombineSolids>(),
    Tool::of::<Extrude>(),
    Tool::of::<Sweep>(),
    Tool::of::<Pattern>(),
    Tool::of::<MakePrimitive>(),
    Tool::of::<RingsAndCones>(),
    Tool::of::<MakeText>(),
    Tool::of::<Move>(),
    Tool::of::<Rotate>(),
    Tool::of::<Scale>(),
    Tool::of::<SetCoordinates>(),
    Tool::of::<SwapAxes>(),
    Tool::of::<Align>(),
    Tool::of::<SpaceEvenly>(),
    Tool::of::<SnapToGrid>(),
    Tool::of::<Slant>(),
];
