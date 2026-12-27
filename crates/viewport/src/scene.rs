use std::sync::Arc;

use mesh::{Placement, Vector};

use crate::{Frame, Trees};

/// Names what something belongs to, for whoever fills the Scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Tag(pub u64);

/// A colour, or how to get one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// The main colour of the [`Instance`].
    Main,
    /// The edge colour of the [`Instance`].
    Edge,
    /// Red, green, blue and opacity.
    Fixed([u8; 4]),
}

/// What is known about the front of a surface. Corners go counter-clockwise around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Nothing.
    Unknown,
    /// Front and back are known.
    Known {
        /// Whether the back may be left out.
        clipped: bool,
    },
}

/// Something that sets a surface apart from the others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mark {
    /// Nothing.
    #[default]
    None,
    /// It is selected.
    Held,
    /// It would come into being.
    Preview,
}

/// A surface with three or four corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    /// Its corners. A triangle has the third one twice.
    pub corners: [Vector<f32>; 4],
    /// The directions of light at its corners, for round looking surfaces. Without them it looks flat.
    pub normals: Option<[Vector<f32>; 4]>,
    /// Its colour.
    pub ink: Ink,
    /// Which side is the front.
    pub side: Side,
    /// What sets it apart.
    pub mark: Mark,
    /// What it belongs to.
    pub tag: Tag,
}

impl Face {
    /// The direction its front points to; its length has no meaning.
    pub fn normal(&self) -> Vector<f32> {
        let [a, b, c, d] = self.corners;
        // The diagonals span the mean plane of a bent surface, and exactly the plane of a triangle.
        (c - a).cross(d - b) + (b - a).cross(c - a)
    }
}

/// A line of even width on the screen, or a dot if both ends are the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    /// Its ends.
    pub ends: [Vector<f32>; 2],
    /// Two points that decide whether it is seen, see [`StrokeRule`].
    pub controls: Option<[Vector<f32>; 2]>,
    /// Its colour.
    pub ink: Ink,
    /// What it belongs to.
    pub tag: Tag,
}

/// Groups strokes that look alike and are shown or hidden together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Layer {
    /// The ground below the part.
    Ground,
    /// Borders of surfaces.
    Border,
    /// Borders of surfaces that come from other files.
    InnerBorder,
    /// Edges.
    Edge,
    /// Edges that are only seen from some directions.
    Conditional,
    /// Measuring lines.
    Measure,
    /// Borders of what is selected.
    HeldBorder,
    /// Selected edges.
    Held,
    /// Lines that would come into being.
    Preview,
    /// Points.
    Point,
    /// Selected points.
    HeldPoint,
    /// Handles, axes and helpers that are always in front.
    Overlay,
}

impl Layer {
    pub(crate) const COUNT: usize = Self::Overlay as usize + 1;
}

/// A piece of the picture that never changes. It is sent to the graphics chip once, however often it is used.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    /// Its surfaces.
    pub faces: Vec<Face>,
    /// Its lines and dots.
    pub strokes: [Vec<Stroke>; Layer::COUNT],
    /// Makes it quick to find things in it.
    pub trees: Trees,
}

impl Model {
    /// Adds a stroke to a layer.
    pub fn draw(&mut self, layer: Layer, stroke: Stroke) {
        self.strokes[layer as usize].push(stroke);
    }

    /// The strokes of a layer.
    pub fn layer(&self, layer: Layer) -> &[Stroke] {
        &self.strokes[layer as usize]
    }

    /// Whether nothing is in it.
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty() && self.strokes.iter().all(Vec::is_empty)
    }
}

/// One use of a [`Model`].
#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    /// What is drawn.
    pub model: Arc<Model>,
    /// Where.
    pub placement: Placement<f32>,
    /// The colour of surfaces that leave it open.
    pub main: [u8; 4],
    /// The colour of edges that leave it open.
    pub edge: [u8; 4],
    /// Whether a mirror or an inversion turned the front inside, so that corners go around it the other way.
    pub inverted: bool,
    /// Whether backs may be left out here at all.
    pub clipped: bool,
    /// What sets all its surfaces apart.
    pub mark: Mark,
    /// What it belongs to. Without one, the tags inside count.
    pub tag: Option<Tag>,
    /// Added to the tags inside, which then say what something is in [`Instance::tag`].
    pub first: u64,
}

impl Instance {
    /// A model where it is, with everything as it says itself.
    pub fn plain(model: Arc<Model>, main: [u8; 4], edge: [u8; 4]) -> Self {
        let placement = Placement::IDENTITY;
        Self { model, placement, main, edge, inverted: false, clipped: true, mark: Mark::None, tag: None, first: 0 }
    }
}

/// Everything there is to see.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    /// What is drawn, in any order.
    pub instances: Vec<Instance>,
}

/// How surfaces are coloured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FaceMode {
    /// In their own colour, seen from both sides.
    #[default]
    Own,
    /// The front in one colour, the back in another.
    Sides,
    /// Their own colour, and the back in a warning colour.
    MarkedBack,
    /// Only fronts are seen.
    FrontOnly,
    /// Not at all.
    Hidden,
}

/// When a stroke with controls is seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrokeRule {
    /// Always.
    #[default]
    Always,
    /// Only while both controls are on the same side of it.
    Controls,
}

/// How the strokes of a layer look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrokeStyle {
    /// Which strokes.
    pub layer: Layer,
    /// The width in pixels.
    pub width: f32,
    /// The colour for all of them, or nothing for their own.
    pub colour: Option<[f32; 4]>,
    /// How far they are pulled towards the eye, so that surfaces they lie on don't cover them. 0.001 is usual.
    pub lift: f32,
    /// When they are seen.
    pub rule: StrokeRule,
    /// How far from the origin they fade away, if they do.
    pub fade: Option<f32>,
}

/// How a view looks.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// How surfaces are coloured.
    pub faces: FaceMode,
    /// Whether light falls on them.
    pub lit: bool,
    /// The layers to draw, from the lowest to the highest. A layer may come twice, for an outline.
    pub strokes: Vec<StrokeStyle>,
    /// The colour of fronts, for [`FaceMode::Sides`].
    pub front: [f32; 3],
    /// The colour of backs.
    pub back: [f32; 3],
    /// The colour of surfaces whose front is not known, where that matters.
    pub unknown: [f32; 3],
    /// The colour of what is selected or would come into being.
    pub held: [f32; 3],
}

/// One picture: from where, and how it looks.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// Camera and place on the screen.
    pub frame: Frame,
    /// Colours, layers and light.
    pub look: Look,
}
