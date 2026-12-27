use serde::{Deserialize, Serialize};
use viewport::Area;

/// How the views share the room they have.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Layout {
    /// One view: its place in [`Viewing::eyes`](crate::Viewing::eyes).
    One(usize),
    /// Two halves with a divider between them.
    Split(Box<Split>),
}

/// Two halves of a [`Layout`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Split {
    /// How the halves lie.
    pub direction: Direction,
    /// How much of the room the first half has, from 0 to 1.
    pub share: f64,
    /// The left or upper half, and the other one.
    pub halves: [Layout; 2],
}

/// How two halves lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    /// Side by side.
    Across,
    /// One above the other.
    Down,
}

impl Layout {
    /// Where every view is in some room, by its place in [`Viewing::eyes`](crate::Viewing::eyes).
    pub fn areas(&self, room: Area) -> Vec<(usize, Area)> {
        match self {
            Self::One(eye) => vec![(*eye, room)],
            Self::Split(split) => {
                let [first, second] = split.rooms(room);
                let mut areas = split.halves[0].areas(first);
                areas.extend(split.halves[1].areas(second));
                areas
            }
        }
    }
}

impl Split {
    /// The room of each half.
    pub fn rooms(&self, room: Area) -> [Area; 2] {
        match self.direction {
            Direction::Across => {
                let width = (room.width * self.share).round();
                [Area { width, ..room }, Area { x: room.x + width, width: room.width - width, ..room }]
            }
            Direction::Down => {
                let height = (room.height * self.share).round();
                [Area { height, ..room }, Area { y: room.y + height, height: room.height - height, ..room }]
            }
        }
    }
}
