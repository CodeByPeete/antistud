use serde::{Deserialize, Serialize};
use viewport::Camera;

/// A direction to look at a part from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Viewpoint {
    /// From the front.
    Front,
    /// From the back.
    Back,
    /// From the left.
    Left,
    /// From the right.
    Right,
    /// From above.
    Top,
    /// From below.
    Bottom,
    /// From a corner, one of eight.
    Corner(Corner),
}

/// The corners of a box, as they are seen in the original program: front and back, left and right, from above or below.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Corner {
    /// The first one.
    FrontTopLeft,
    /// The second one, and so on.
    FrontTopRight,
    /// The third.
    BackTopRight,
    /// The fourth.
    BackTopLeft,
    /// The fifth.
    BackBottomRight,
    /// The sixth.
    FrontBottomRight,
    /// The seventh.
    FrontBottomLeft,
    /// The last one.
    BackBottomLeft,
}

impl Corner {
    /// All in the order in which they follow each other.
    pub const ALL: [Self; 8] = [
        Self::FrontTopLeft,
        Self::FrontTopRight,
        Self::BackTopRight,
        Self::BackTopLeft,
        Self::BackBottomRight,
        Self::FrontBottomRight,
        Self::FrontBottomLeft,
        Self::BackBottomLeft,
    ];

    const fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
}

impl Viewpoint {
    /// The ones with a name of their own. Any corner stands for all of them.
    pub const NAMED: [Self; 7] = [
        Self::Corner(Corner::FrontTopRight),
        Self::Front,
        Self::Back,
        Self::Left,
        Self::Right,
        Self::Top,
        Self::Bottom,
    ];

    /// What people read.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Front => "Front",
            Self::Back => "Back",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Top => "Top",
            Self::Bottom => "Bottom",
            Self::Corner(_) => "Three quarters",
        }
    }

    /// How far to turn to the side and to the top from the front, in degrees.
    const fn angles(self) -> (f64, f64) {
        match self {
            Self::Front => (0.0, 0.0),
            Self::Back => (180.0, 0.0),
            Self::Left => (90.0, 0.0),
            Self::Right => (-90.0, 0.0),
            Self::Top => (0.0, 90.0),
            Self::Bottom => (0.0, -90.0),
            Self::Corner(Corner::FrontTopLeft) => (-45.0, 45.0),
            Self::Corner(Corner::FrontTopRight) => (45.0, 45.0),
            Self::Corner(Corner::BackTopRight) => (135.0, 45.0),
            Self::Corner(Corner::BackTopLeft) => (-135.0, 45.0),
            Self::Corner(Corner::BackBottomRight) => (-135.0, -45.0),
            Self::Corner(Corner::FrontBottomRight) => (-45.0, -45.0),
            Self::Corner(Corner::FrontBottomLeft) => (45.0, -45.0),
            Self::Corner(Corner::BackBottomLeft) => (135.0, -45.0),
        }
    }

    /// From here to the origin, as large as before.
    pub fn camera(self, scale: f64) -> Camera {
        let (yaw, pitch) = self.angles();
        Camera { scale, ..Camera::turned(yaw, pitch) }
    }

    /// Where a camera looks from, if that is one of these.
    pub fn of(camera: &Camera) -> Option<Self> {
        let corners = Corner::ALL.into_iter().map(Self::Corner);
        let mut all = Self::NAMED.into_iter().skip(1).chain(corners);
        all.find(|viewpoint| {
            let other = viewpoint.camera(1.0).orientation;
            let pairs = camera.orientation.0.iter().zip(&other.0);
            pairs.into_iter().all(|(axis, other)| axis.dot(*other) > 1.0 - 1e-9)
        })
    }

    /// The corner to look from after another direction: the next one after a corner, otherwise the first.
    pub fn next_corner(before: Option<Self>) -> Self {
        Self::Corner(match before {
            Some(Self::Corner(corner)) => corner.next(),
            _ => Corner::FrontTopLeft,
        })
    }
}

#[cfg(test)]
mod tests {
    use mesh::Vector;
    use viewport::{Area, Frame};

    use super::*;

    /// `PerspectiveCalculator.setPerspective` of the original: its matrices, column by column.
    const ORIGINAL: [(Viewpoint, [[f64; 3]; 3]); 14] = [
        (Viewpoint::Front, [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]]),
        (Viewpoint::Back, [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]),
        (Viewpoint::Left, [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]]),
        (Viewpoint::Right, [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]]),
        (Viewpoint::Top, [[-1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, -1.0, 0.0]]),
        (Viewpoint::Bottom, [[-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]]),
        (Viewpoint::Corner(Corner::FrontTopLeft), [[-C, 0.5, 0.5], [0.0, C, -C], [-C, -0.5, -0.5]]),
        (Viewpoint::Corner(Corner::FrontTopRight), [[-C, -0.5, -0.5], [0.0, C, -C], [C, -0.5, -0.5]]),
        (Viewpoint::Corner(Corner::BackTopRight), [[C, -0.5, -0.5], [0.0, C, -C], [C, 0.5, 0.5]]),
        (Viewpoint::Corner(Corner::BackTopLeft), [[C, 0.5, 0.5], [0.0, C, -C], [-C, 0.5, 0.5]]),
        (Viewpoint::Corner(Corner::BackBottomRight), [[C, -0.5, 0.5], [0.0, C, C], [-C, -0.5, 0.5]]),
        (Viewpoint::Corner(Corner::FrontBottomRight), [[-C, -0.5, 0.5], [0.0, C, C], [-C, 0.5, -0.5]]),
        (Viewpoint::Corner(Corner::FrontBottomLeft), [[-C, 0.5, -0.5], [0.0, C, C], [C, 0.5, -0.5]]),
        (Viewpoint::Corner(Corner::BackBottomLeft), [[C, 0.5, -0.5], [0.0, C, C], [C, -0.5, 0.5]]),
    ];
    const C: f64 = std::f64::consts::FRAC_1_SQRT_2;

    /// proves: RND-044 RND-045
    #[test]
    fn every_direction_shows_points_where_the_original_does() {
        let area = Area { x: 0.0, y: 0.0, width: 400.0, height: 300.0 };
        for (viewpoint, columns) in ORIGINAL {
            let frame = Frame { camera: viewpoint.camera(10.0), area };
            for point in [[3.0, 5.0, 7.0], [-2.0, 11.0, 1.0], [4.0, -6.0, 9.0]] {
                let along = |row: usize| (0..3).map(|at| columns[at][row] * point[at]).sum::<f64>();
                // `getScreenCoordinatesFrom3D`
                let expected = [200.0 - along(0) * 10.0, 150.0 + along(1) * 10.0];
                let [x, y, _] = frame.project(Vector(point)).0;
                let distance = (x - expected[0]).hypot(y - expected[1]);
                assert!(distance < 0.02, "{viewpoint:?} {point:?}: {x} {y}, not {expected:?}");
            }
            assert_eq!(Viewpoint::of(&frame.camera), Some(viewpoint));
        }
    }

    /// proves: RND-045
    #[test]
    fn corners_follow_each_other() {
        let mut now = Some(Viewpoint::Top);
        for corner in Corner::ALL.into_iter().chain([Corner::FrontTopLeft]) {
            now = Some(Viewpoint::next_corner(now));
            assert_eq!(now, Some(Viewpoint::Corner(corner)));
        }
        let turned = Viewpoint::Front.camera(1.0).orbited(3.0, 0.0);
        assert_eq!(Viewpoint::of(&turned), None, "a turned view has no name");
    }
}
