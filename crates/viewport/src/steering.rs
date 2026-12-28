use mesh::{Matrix, Vector};
use serde::{Deserialize, Serialize};

use crate::{Area, Camera};

/// How many pixels of the page one unit has at the usual size, which the original calls 1 %.
pub const USUAL_SCALE: f64 = 10.0;
/// The smallest and the largest number of pixels for one unit.
const SCALES: [f64; 2] = [0.1, 100_000.0];
/// How many steps make something ten times as large.
const STEPS: f64 = 10.0;

/// How the pointer moves a camera while it is dragged. It always counts from where the drag began, so small errors
/// can't add up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steering {
    /// The camera when the drag began.
    pub camera: Camera,
    /// Where the drag began, in pixels from the corner of the view.
    pub start: [f64; 2],
    /// What it does.
    pub kind: SteeringKind,
}

/// What dragging does to a camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SteeringKind {
    /// Turns it.
    Turn,
    /// Moves it.
    Pan,
}

/// Keys that are held while something is dragged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// The key Shift.
    pub shift: bool,
    /// The key Control, or Command.
    pub control: bool,
    /// The key Alt.
    pub alt: bool,
}

impl Steering {
    /// The camera when the pointer is here. `step` is for turning around a single axis, in degrees.
    pub fn camera(&self, [x, y]: [f64; 2], area: Area, held: Held, step: f64) -> Camera {
        let (right, down) = (x - self.start[0], y - self.start[1]);
        match self.kind {
            SteeringKind::Pan => {
                let (right, down) = (if held.shift { 0.0 } else { right }, if held.control { 0.0 } else { down });
                self.camera.panned(right, down)
            }
            SteeringKind::Turn => {
                let [across, along, away] = self.camera.orientation.0;
                let snapped = |degrees: f64| if step > 0.0 { (degrees / step).trunc() * step } else { degrees };
                let sideways = 180.0 * right / area.width.max(1.0);
                let forwards = 180.0 * down / area.height.max(1.0);
                // The camera goes the other way than what it sees.
                let turn = if held.control {
                    let angle = |[x, y]: [f64; 2]| (y - area.height / 2.0).atan2(x - area.width / 2.0).to_degrees();
                    Matrix::rotation(away, -snapped(angle([x, y]) - angle(self.start)))
                } else if held.alt {
                    Matrix::rotation(along, -snapped(sideways))
                } else if held.shift {
                    Matrix::rotation(across, -snapped(forwards))
                } else {
                    Matrix::rotation(across, -forwards) * Matrix::rotation(along, -sideways)
                };
                self.camera.rotated(turn)
            }
        }
    }
}

/// The same camera some steps nearer, or farther away if there are less than 0, around the middle of the picture. A
/// camera beyond the limits, as for a very large part, can only come back.
pub fn zoomed(camera: Camera, steps: f64) -> Camera {
    let [least, most] = [SCALES[0].min(camera.scale), SCALES[1].max(camera.scale)];
    Camera { scale: (camera.scale * 10_f64.powf(steps / STEPS)).clamp(least, most), ..camera }
}

/// How deep the places at the borders of a view are that move the picture, and how far they reach to both sides of the
/// middle of a border, in pixels.
const BORDER: [f64; 2] = [25.0, 75.0];

/// Where the picture goes while the pointer rests at this place of a view: towards the border that it is at, as a
/// direction to the right and down.
pub fn border(area: Area, [x, y]: [f64; 2]) -> Option<[f64; 2]> {
    let [depth, reach] = BORDER;
    let is_middle = |at: f64, size: f64| (at - size / 2.0).abs() <= reach;
    let side = |at: f64, size: f64| match at {
        at if (0.0..=depth).contains(&at) => Some(-1.0),
        at if (size - depth..=size).contains(&at) => Some(1.0),
        _ => None,
    };
    let across = side(x, area.width).filter(|_| is_middle(y, area.height)).map(|right| [right, 0.0]);
    across.or_else(|| side(y, area.height).filter(|_| is_middle(x, area.width)).map(|down| [0.0, down]))
}

/// The camera on the shortest way from one direction to another, after this part of the way, from 0 to 1. Everything
/// else is already as at the end.
pub fn between(from: &Camera, to: &Camera, part: f64) -> Camera {
    if part >= 1.0 {
        return *to;
    }
    let turn = Matrix::from_columns(to.orientation.0) * from.orientation;
    let [x, y, z] = turn.0;
    let angle = ((x[0] + y[1] + z[2] - 1.0) / 2.0).clamp(-1.0, 1.0).acos().to_degrees();
    let axis = if angle < 179.0 {
        Vector([z[1] - y[2], x[2] - z[0], y[0] - x[1]])
    } else {
        // Half a turn: the axis is what doesn't change its direction.
        let stays = [0, 1, 2].map(|at| turn.columns()[at] + Vector::AXES[at]);
        stays.into_iter().fold(Vector::ZERO, |most, next| if next.length() > most.length() { next } else { most })
    };
    Camera { orientation: from.orientation, ..*to }.rotated(Matrix::rotation(axis, angle * part))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Frame;

    const AREA: Area = Area { x: 0.0, y: 0.0, width: 400.0, height: 200.0 };

    fn dragged(kind: SteeringKind, to: [f64; 2], held: Held, step: f64) -> Frame {
        let start = Steering { camera: Camera::FRONT, start: [200.0, 100.0], kind };
        Frame { camera: start.camera(to, AREA, held, step), area: AREA }
    }

    fn near(found: Vector<f64>, expected: [f64; 3]) {
        let distance = (found - Vector(expected)).length();
        assert!(distance < 1e-9, "{found:?} instead of {expected:?}");
    }

    const TOWARDS_VIEWER: Vector<f64> = Vector([0.0, 0.0, -1.0]);
    const NOTHING_HELD: Held = Held { shift: false, control: false, alt: false };

    /// proves: RND-047
    #[test]
    fn the_whole_view_is_half_a_turn_and_the_front_follows_the_pointer() {
        let side = dragged(SteeringKind::Turn, [400.0, 100.0], NOTHING_HELD, 11.25);
        near(side.project(TOWARDS_VIEWER), [201.0, 100.0, 0.0]);
        let below = dragged(SteeringKind::Turn, [200.0, 200.0], NOTHING_HELD, 11.25);
        near(below.project(TOWARDS_VIEWER), [200.0, 101.0, 0.0]);
        // First up and down, then to the side, as the original does.
        let both = dragged(SteeringKind::Turn, [400.0, 200.0], NOTHING_HELD, 11.25);
        near(both.project(TOWARDS_VIEWER), [200.0, 101.0, 0.0]);
        near(both.project(Vector([0.0, 1.0, 0.0])), [199.0, 100.0, 0.0]);
    }

    /// proves: RND-048
    #[test]
    fn held_keys_turn_around_one_axis_in_steps() {
        let held = |shift, control, alt| Held { shift, control, alt };
        let orientation = |to, held| dragged(SteeringKind::Turn, to, held, 30.0).camera.orientation;
        // 50 of 400 pixels are 22.5 degrees, 100 are 45.
        assert_eq!(orientation([250.0, 190.0], held(false, false, true)), Camera::FRONT.orientation);
        let expected = Camera::FRONT.rotated(Matrix::rotation(Vector([0.0, -1.0, 0.0]), -30.0)).orientation;
        assert_eq!(orientation([300.0, 190.0], held(false, false, true)), expected);
        assert_eq!(orientation([300.0, 190.0], held(true, false, true)), expected, "Alt wins over Shift");
        let expected = Camera::FRONT.rotated(Matrix::rotation(Vector([1.0, 0.0, 0.0]), -30.0)).orientation;
        assert_eq!(orientation([300.0, 140.0], held(true, false, false)), expected);
        let from = Steering { camera: Camera::FRONT, start: [300.0, 100.0], kind: SteeringKind::Turn };
        let rolled = Frame { camera: from.camera([200.0, 150.0], AREA, held(true, true, true), 30.0), area: AREA };
        near(rolled.project(Vector([1.0, 0.0, 0.0])), [200.0, 101.0, 0.0]);
    }

    /// proves: RND-049
    #[test]
    fn the_part_moves_with_the_pointer() {
        let held = |shift, control| Held { shift, control, alt: false };
        let origin = |held| dragged(SteeringKind::Pan, [230.0, 60.0], held, 11.25).project(Vector::ZERO);
        near(origin(held(false, false)), [230.0, 60.0, 0.0]);
        near(origin(held(true, false)), [200.0, 60.0, 0.0]);
        near(origin(held(false, true)), [230.0, 100.0, 0.0]);
    }

    /// proves: RND-051
    #[test]
    fn ten_steps_make_it_ten_times_as_large_within_limits() {
        let usual = Camera { scale: USUAL_SCALE, ..Camera::FRONT };
        assert!((zoomed(usual, 1.0).scale - 12.589_254_117_941_675).abs() < 1e-12);
        assert!((zoomed(usual, -10.0).scale - 1.0).abs() < 1e-12);
        assert_eq!(zoomed(usual, 41.0).scale, 100_000.0);
        assert_eq!(zoomed(usual, -21.0).scale, 0.1);
        assert_eq!(zoomed(usual, 1.0).centre, usual.centre);
        let far = Camera { scale: 0.003, ..usual };
        assert_eq!(zoomed(far, -1.0).scale, 0.003, "a part that is too large never jumps nearer");
        assert!(zoomed(far, 1.0).scale > 0.003);
    }

    /// proves: RND-057
    #[test]
    fn the_middle_of_each_border_moves_the_picture() {
        let found = [[5.0, 100.0], [395.0, 30.0], [200.0, 10.0], [130.0, 199.0], [5.0, 10.0], [200.0, 100.0]];
        let expected = [Some([-1.0, 0.0]), Some([1.0, 0.0]), Some([0.0, -1.0]), Some([0.0, 1.0]), None, None];
        assert_eq!(found.map(|at| border(AREA, at)), expected);
    }

    #[test]
    fn the_way_between_two_directions_is_short_and_ends_there() {
        use crate::Viewpoint::{Back, Bottom, Front, Left, Top};
        for (from, to, degrees) in [(Front, Left, 90.0), (Front, Back, 180.0), (Top, Bottom, 180.0), (Left, Top, 120.0)]
        {
            let [from, to] = [from, to].map(|viewpoint| viewpoint.camera(3.0));
            let steps: Vec<_> = (0..=8).map(|step| between(&from, &to, f64::from(step) / 8.0)).collect();
            assert_eq!(steps[8], to);
            for pair in steps.windows(2) {
                let turned = pair[0].orientation.0.into_iter().zip(pair[1].orientation.0);
                let most = turned.map(|(before, after)| before.dot(after).clamp(-1.0, 1.0).acos().to_degrees());
                let most = most.fold(0.0, f64::max);
                assert!(most <= degrees / 8.0 + 0.01, "{most} at once from {from:?}");
            }
        }
    }
}
