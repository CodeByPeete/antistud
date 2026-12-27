use ldraw::Colour;
use serde::{Deserialize, Serialize};
use tools::{Growth, Kinds};
use viewport::{Area, Camera, Frame};

use crate::{Adding, Display, Handling, Layout, PartId, Snap};

/// How the user looks at parts and works on them by hand: what is shown, from where, what the pointer does, and how the
/// page is arranged. It says nothing about the parts themselves.
#[derive(Clone, Debug, PartialEq)]
pub struct Viewing {
    /// The views, named by their place in this list.
    pub eyes: Vec<Eye>,
    /// How they share the room.
    pub layout: Layout,
    /// The view that was used last.
    pub active: usize,
    /// What the main colour looks like.
    pub main: Colour,
    /// How wide edges are, in pixels. 0 hides them.
    pub line_width: f32,
    /// What the pointer selects.
    pub aim: Aim,
    /// Which kinds can be selected.
    pub kinds: Kinds,
    /// How a selection grows.
    pub growth: Growth,
    /// What dragging does.
    pub act: Act,
    /// How far each step of a movement goes.
    pub snap: Snap,
    /// How the handles are used.
    pub handling: Handling,
    /// The shape that is being added.
    pub adding: Option<Adding>,
    /// Which places of the page are open.
    pub places: Places,
}

/// One view of a part.
#[derive(Clone, Debug, PartialEq)]
pub struct Eye {
    /// From where the part is seen.
    pub camera: Camera,
    /// What is shown.
    pub display: Display,
    /// Whether the direction can't be changed.
    pub is_locked: bool,
    /// The part it stays with, whichever part is worked on.
    pub part: Option<PartId>,
}

/// What dragging does with what is selected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Act {
    /// Nothing: it selects.
    #[default]
    Select,
    /// Moves it.
    Move,
    /// Turns it.
    Rotate,
    /// Makes it larger or smaller.
    Scale,
    /// Has handles for all three.
    All,
}

/// What the pointer is looking for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aim {
    /// Points.
    #[default]
    Points,
    /// Edges, conditional lines and distances.
    Edges,
    /// Surfaces and angles.
    Faces,
    /// Used files.
    Subparts,
}

/// Which places of the page are open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Places {
    /// The left side, with what can be taken from.
    pub left: bool,
    /// The right side, with what can be changed.
    pub right: bool,
    /// The text.
    pub text: bool,
    /// Whether the right side shows the tools and not the selection.
    pub tools: bool,
}

impl Default for Viewing {
    fn default() -> Self {
        Self {
            eyes: vec![Eye::default()],
            layout: Layout::One(0),
            active: 0,
            main: Colour::Code(7),
            line_width: 1.5,
            aim: Aim::Faces,
            kinds: Kinds::default(),
            growth: Growth::default(),
            act: Act::Select,
            snap: Snap::default(),
            handling: Handling::default(),
            adding: None,
            places: Places::default(),
        }
    }
}

impl Default for Eye {
    fn default() -> Self {
        Self { camera: Camera::turned(30.0, 25.0), display: Display::default(), is_locked: false, part: None }
    }
}

impl Default for Places {
    fn default() -> Self {
        Self { left: true, right: true, text: true, tools: false }
    }
}

impl Viewing {
    /// The view that was used last.
    pub fn eye(&self) -> &Eye {
        &self.eyes[self.active]
    }

    /// The view that was used last, to change it.
    pub fn eye_mut(&mut self) -> &mut Eye {
        &mut self.eyes[self.active]
    }

    /// Where every view is in some room, and from where it shows the part.
    pub fn frames(&self, room: Area) -> Vec<(usize, Frame)> {
        let areas = self.layout.areas(room).into_iter();
        areas.map(|(at, area)| (at, Frame { camera: self.eyes[at].camera, area })).collect()
    }
}
