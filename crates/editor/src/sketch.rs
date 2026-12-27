/// Something flat that is drawn over a view: handles, rulers, letters, numbers. Places are in pixels from the top left
/// corner of the view.
#[derive(Clone, Debug, PartialEq)]
pub struct Sketch {
    /// What it looks like.
    pub form: Form,
    /// Which colour it has.
    pub role: Role,
}

/// What a [`Sketch`] looks like.
#[derive(Clone, Debug, PartialEq)]
pub enum Form {
    /// A line through some points.
    Line {
        /// The points.
        points: Vec<[f64; 2]>,
        /// How wide it is.
        width: f64,
    },
    /// A surface with some corners.
    Area(Vec<[f64; 2]>),
    /// A filled circle.
    Dot {
        /// Its middle.
        at: [f64; 2],
        /// Its radius.
        radius: f64,
    },
    /// Words around a point.
    Words {
        /// The point.
        at: [f64; 2],
        /// The words.
        words: String,
    },
}

/// What a [`Sketch`] stands for, which decides its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// Has to do with x, y or z: 0, 1 or 2.
    Axis(usize),
    /// Must be seen on the background.
    Ink,
    /// A help that should not catch the eye.
    Quiet,
    /// Is held or about to happen.
    Held,
    /// Words on something coloured.
    OnColour,
}
