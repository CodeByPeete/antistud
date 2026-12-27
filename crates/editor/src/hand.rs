use std::collections::BTreeMap;

use tools::{Selection, keyed};
use viewport::{Area, Camera, Frame};

use crate::stages::Shown;
use crate::{Editor, Held, Part, PartId, Problem, Stages, Steering, SteeringKind, Target, Viewing, zoomed};

/// What the pointer does in the views: a state machine from presses, movements and releases to [`Deed`]s. It never
/// changes anything itself, and it doesn't matter where its events come from.
#[derive(Debug, Default)]
pub struct Hand {
    /// Where every pointer is that is pressed.
    pointers: BTreeMap<i32, [f64; 2]>,
    doing: Option<Doing>,
}

/// What can be seen while the hand works.
pub struct Sight<'a> {
    /// The parts.
    pub editor: &'a Editor,
    /// How the user looks at them.
    pub viewing: &'a Viewing,
    /// What is in the views.
    pub stages: &'a Stages,
    /// The room for all views, in pixels. All places are measured in it.
    pub room: Area,
}

/// A pointer that is pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press {
    /// Tells pointers apart that are pressed at the same time.
    pub pointer: i32,
    /// Where.
    pub at: [f64; 2],
    /// With what.
    pub button: Button,
}

/// What a pointer is pressed with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// The usual button, or the tip of a pen.
    Left,
    /// The wheel.
    Middle,
    /// The other button.
    Right,
    /// A finger.
    Finger,
}

/// Something that the hand did.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    /// Changed how the user looks at parts.
    View(ViewDeed),
    /// Changed the parts, or what is selected in them.
    Edit(EditDeed),
    /// Asked for the menu of a view, at this place.
    Menu(usize, [f64; 2]),
}

/// Something that the hand did with the views.
#[derive(Clone, Debug, PartialEq)]
pub enum ViewDeed {
    /// Began to work in a view.
    Enter(usize),
    /// Moved the camera of a view.
    Look(usize, Camera),
}

/// Something that the hand did with the parts.
#[derive(Clone, Debug, PartialEq)]
pub enum EditDeed {
    /// Works on the part of another view.
    Show(PartId),
    /// Selected something.
    Select(Selection),
}

/// What the pressed pointers are doing.
#[derive(Clone, Debug)]
enum Doing {
    /// Pressed, but not far enough moved to say what for.
    Press { eye: usize, start: [f64; 2], button: Button },
    /// Moves the camera.
    Steer { eye: usize, steering: Steering },
    /// Draws a rectangle around what will be selected.
    Band { eye: usize, start: [f64; 2], end: [f64; 2] },
    /// Moves and scales with two fingers.
    Pinch { eye: usize, camera: Camera, start: [[f64; 2]; 2] },
}

/// How far a pressed pointer can move and still mean the place where it was pressed, in pixels.
const STILL: f64 = 4.0;

impl ViewDeed {
    /// Does it.
    pub fn apply(self, viewing: &mut Viewing) {
        match self {
            Self::Enter(eye) => drop(viewing.enter(eye)),
            Self::Look(eye, camera) => viewing.look(eye, camera),
        }
    }
}

impl EditDeed {
    /// Does it.
    pub fn apply(self, editor: &mut Editor) -> Result<(), Problem> {
        match self {
            Self::Show(part) => editor.show(part),
            Self::Select(selection) => editor.select(selection)?,
        }
        Ok(())
    }
}

impl Sight<'_> {
    fn frame(&self, eye: usize) -> Option<Frame> {
        self.viewing.frames(self.room).into_iter().find_map(|(at, frame)| (at == eye).then_some(frame))
    }

    fn at(&self, at: [f64; 2]) -> Option<Shown<'_>> {
        self.stages.at(self.viewing, self.room, at)
    }
}

/// A place of the room, seen from the corner of a view.
fn inside(area: Area, [x, y]: [f64; 2]) -> [f64; 2] {
    [x - area.x, y - area.y]
}

impl Hand {
    /// A pointer is pressed.
    pub fn press(&mut self, sight: &Sight<'_>, press: Press) -> Vec<Deed> {
        let Some(eye) = sight.viewing.frames(sight.room).into_iter().find_map(|(eye, frame)| {
            let [x, y] = press.at;
            frame.area.contains(x, y).then_some(eye)
        }) else {
            return Vec::new();
        };
        self.pointers.insert(press.pointer, press.at);
        if let [first, second] = self.pointers.values().copied().collect::<Vec<_>>()[..] {
            if press.button == Button::Finger {
                let eye = self.doing.as_ref().map_or(eye, Doing::eye);
                self.doing = Some(Doing::Pinch { eye, camera: sight.viewing.eyes[eye].camera, start: [first, second] });
            }
            return Vec::new();
        }
        self.doing = Some(Doing::Press { eye, start: press.at, button: press.button });
        let part = sight.viewing.eyes[eye].part.filter(|part| sight.editor.part().map(Part::id) != Some(*part));
        let enter = (eye != sight.viewing.active || part.is_some()).then_some(Deed::View(ViewDeed::Enter(eye)));
        enter.into_iter().chain(part.map(|part| Deed::Edit(EditDeed::Show(part)))).collect()
    }

    /// A pointer moved, pressed or not.
    pub fn moved(&mut self, sight: &Sight<'_>, pointer: i32, at: [f64; 2], held: Held) -> Vec<Deed> {
        if let Some(place) = self.pointers.get_mut(&pointer) {
            *place = at;
        }
        if let Some(Doing::Press { eye, start, button }) = self.doing {
            if (at[0] - start[0]).hypot(at[1] - start[1]) < STILL {
                return Vec::new();
            }
            self.doing = Self::drag(sight, eye, start, button);
        }
        match &mut self.doing {
            Some(Doing::Steer { eye, steering }) => {
                let (eye, steering) = (*eye, *steering);
                let Some(Frame { area, .. }) = sight.frame(eye) else { return Vec::new() };
                let step = sight.viewing.snap.steps().turn.to_f64();
                vec![Deed::View(ViewDeed::Look(eye, steering.camera(inside(area, at), area, held, step)))]
            }
            Some(Doing::Band { end, .. }) => {
                *end = at;
                Vec::new()
            }
            Some(Doing::Pinch { eye, camera, start }) => {
                let (eye, camera, start) = (*eye, *camera, *start);
                let Some(Frame { area, .. }) = sight.frame(eye) else { return Vec::new() };
                let [first, second] = self.pointers.values().copied().collect::<Vec<_>>()[..] else {
                    return Vec::new();
                };
                vec![Deed::View(ViewDeed::Look(eye, pinched(camera, area, start, [first, second])))]
            }
            Some(Doing::Press { .. }) | None => Vec::new(),
        }
    }

    /// What dragging does that began here.
    fn drag(sight: &Sight<'_>, eye: usize, start: [f64; 2], button: Button) -> Option<Doing> {
        let kind = match button {
            Button::Left => return Some(Doing::Band { eye, start, end: start }),
            Button::Finger => SteeringKind::Turn,
            Button::Middle | Button::Right => sight.viewing.mouse.steering(button == Button::Middle),
        };
        if kind == SteeringKind::Turn && sight.viewing.eyes[eye].is_locked {
            return None;
        }
        let Frame { camera, area } = sight.frame(eye)?;
        Some(Doing::Steer { eye, steering: Steering { camera, start: inside(area, start), kind } })
    }

    /// A pointer is let go.
    pub fn release(&mut self, sight: &Sight<'_>, pointer: i32, held: Held) -> Vec<Deed> {
        self.pointers.remove(&pointer);
        match self.doing.take() {
            Some(Doing::Press { eye, start, button: Button::Right }) => vec![Deed::Menu(eye, start)],
            Some(Doing::Press { start, button: Button::Left | Button::Finger, .. }) => {
                sight.at(start).and_then(|shown| pressed(sight, &shown, start, held)).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    /// Lets go of everything without finishing it.
    pub fn cancel(&mut self) -> Vec<Deed> {
        self.pointers.clear();
        self.doing = None;
        Vec::new()
    }

    /// Whether something is held or drawn, so that nothing else may get in its way.
    pub const fn is_busy(&self) -> bool {
        self.doing.is_some()
    }

    /// The rectangle around what will be selected.
    pub fn band(&self) -> Option<Area> {
        let Some(Doing::Band { start, end, .. }) = &self.doing else { return None };
        let [x, y] = [0, 1].map(|axis| start[axis].min(end[axis]));
        Some(Area { x, y, width: (start[0] - end[0]).abs(), height: (start[1] - end[1]).abs() })
    }
}

impl Doing {
    const fn eye(&self) -> usize {
        match self {
            Self::Press { eye, .. } | Self::Steer { eye, .. } | Self::Band { eye, .. } | Self::Pinch { eye, .. } => {
                *eye
            }
        }
    }
}

/// The camera with which two points stay under two fingers.
fn pinched(camera: Camera, area: Area, start: [[f64; 2]; 2], now: [[f64; 2]; 2]) -> Camera {
    let middle = |[a, b]: [[f64; 2]; 2]| inside(area, [0, 1].map(|axis| f64::midpoint(a[axis], b[axis])));
    let distance = |[a, b]: [[f64; 2]; 2]| (a[0] - b[0]).hypot(a[1] - b[1]).max(1.0);
    let ([from_x, from_y], [x, y]) = (middle(start), middle(now));
    let wanted = zoomed(camera, 10.0 * (distance(now) / distance(start)).log10()).scale / camera.scale;
    camera.zoomed(wanted, &Frame { camera, area }, from_x, from_y).panned(x - from_x, y - from_y)
}

/// Selects what was pressed, or changes whether it is selected if Control is held.
fn pressed(sight: &Sight<'_>, shown: &Shown<'_>, at: [f64; 2], held: Held) -> Option<Deed> {
    let [x, y] = inside(shown.view.frame.area, at);
    let target = shown.stage.target(sight.editor, &shown.view, x, y, sight.viewing.aim);
    let before = sight.editor.part()?.selection();
    let mut selection = if held.control { before.clone() } else { Selection::default() };
    match target {
        Some(Target::Point(point)) => {
            for (key, point) in keyed([point]) {
                if selection.points.remove(&key).is_none() {
                    selection.points.insert(key, point);
                }
            }
        }
        Some(Target::Line(line)) => {
            if !selection.lines.remove(&line) {
                selection.lines.insert(line);
            }
        }
        Some(Target::Inside(line, at)) => {
            if !selection.inside.remove(&(line, at)) {
                selection.inside.insert((line, at));
            }
        }
        None => {}
    }
    Some(Deed::Edit(EditDeed::Select(selection)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test may stop")]
mod tests {
    use ldraw::Document;

    use super::*;
    use crate::USUAL_SCALE;

    /// A square of 20 units in the plane of the screen, seen from the front in the left one of two views.
    struct Table {
        editor: Editor,
        viewing: Viewing,
        stages: Stages,
        hand: Hand,
        deeds: Vec<Deed>,
    }

    const ROOM: Area = Area { x: 0.0, y: 0.0, width: 800.0, height: 400.0 };

    impl Table {
        fn new() -> Self {
            let mut editor = Editor::new();
            let document = Document::parse("4 16 -10 -10 0 -10 10 0 10 10 0 10 -10 0");
            editor.open("a.dat", None, document);
            let mut viewing = Viewing::default();
            viewing.follow(&editor);
            for id in ["split-beside", "view-front"] {
                editor.run(&mut viewing, id).unwrap();
            }
            viewing.eyes.iter_mut().for_each(|eye| eye.camera.scale = USUAL_SCALE);
            let mut stages = Stages::default();
            stages.refresh(&editor, &viewing);
            Self { editor, viewing, stages, hand: Hand::default(), deeds: Vec::new() }
        }

        fn act(&mut self, act: impl FnOnce(&mut Hand, &Sight<'_>) -> Vec<Deed>) {
            let Self { editor, viewing, stages, hand, deeds } = self;
            let found = act(hand, &Sight { editor, viewing, stages, room: ROOM });
            for deed in found {
                deeds.push(deed.clone());
                match deed {
                    Deed::View(deed) => deed.apply(viewing),
                    Deed::Edit(deed) => deed.apply(editor).unwrap(),
                    Deed::Menu(..) => {}
                }
            }
            stages.refresh(editor, viewing);
        }

        fn press(&mut self, pointer: i32, button: Button, at: [f64; 2]) {
            self.act(|hand, sight| hand.press(sight, Press { pointer, at, button }));
        }

        fn moved(&mut self, pointer: i32, at: [f64; 2]) {
            self.act(|hand, sight| hand.moved(sight, pointer, at, Held::default()));
        }

        fn release(&mut self, pointer: i32) {
            self.act(|hand, sight| hand.release(sight, pointer, Held::default()));
        }

        fn origin(&self, eye: usize) -> [f64; 2] {
            let (_, frame) = self.viewing.frames(ROOM)[eye];
            let [x, y, _] = frame.project(mesh::Vector::ZERO).0;
            [x, y]
        }
    }

    /// proves: INT-034 RND-047 RND-049 RND-046
    #[test]
    fn the_middle_button_turns_and_the_right_one_moves_or_the_other_way_round() {
        let mut table = Table::new();
        let drag = |table: &mut Table, button| {
            table.press(1, button, [200.0, 200.0]);
            table.moved(1, [230.0, 190.0]);
            table.release(1);
        };
        drag(&mut table, Button::Right);
        assert_eq!(table.origin(0), [230.0, 190.0]);
        assert_eq!(table.origin(1), [200.0, 200.0], "the other view stays");
        let before = table.viewing.eyes[0].camera;
        drag(&mut table, Button::Middle);
        assert_ne!(table.viewing.eyes[0].camera.orientation, before.orientation);
        table.viewing.eyes[0].camera = before;
        table.viewing.mouse.swaps_buttons = true;
        drag(&mut table, Button::Middle);
        assert_eq!(table.origin(0), [260.0, 180.0]);
        table.viewing.eyes[0].is_locked = true;
        let before = table.viewing.eyes[0].camera;
        drag(&mut table, Button::Right);
        assert_eq!(table.viewing.eyes[0].camera, before, "locked");
    }

    /// proves: RND-087
    #[test]
    fn a_short_press_of_the_right_button_asks_for_the_menu() {
        let mut table = Table::new();
        table.press(1, Button::Right, [500.0, 100.0]);
        table.moved(1, [502.0, 101.0]);
        table.release(1);
        assert_eq!(table.deeds, [Deed::View(ViewDeed::Enter(1)), Deed::Menu(1, [500.0, 100.0])]);
    }

    #[test]
    fn two_fingers_move_and_scale_and_one_turns() {
        let mut table = Table::new();
        table.press(1, Button::Finger, [150.0, 200.0]);
        table.press(2, Button::Finger, [250.0, 200.0]);
        table.moved(1, [110.0, 220.0]);
        table.moved(2, [310.0, 220.0]);
        assert_eq!(table.origin(0).map(f64::round), [210.0, 220.0], "the point between the fingers stays there");
        assert!((table.viewing.eyes[0].camera.scale - 2.0 * USUAL_SCALE).abs() < 1e-9);
        table.release(1);
        table.moved(2, [100.0, 100.0]);
        assert_eq!(table.origin(0).map(f64::round), [210.0, 220.0], "a finger that is left doesn't jump");
        table.release(2);
        let before = table.viewing.eyes[0].camera;
        table.press(3, Button::Finger, [150.0, 200.0]);
        table.moved(3, [190.0, 200.0]);
        assert_ne!(table.viewing.eyes[0].camera.orientation, before.orientation);
    }

    #[test]
    fn a_press_selects_and_a_cancelled_one_does_nothing() {
        let mut table = Table::new();
        table.press(1, Button::Left, [220.0, 220.0]);
        table.release(1);
        assert_eq!(table.editor.part().unwrap().selection().lines.len(), 1);
        table.press(1, Button::Left, [20.0, 20.0]);
        table.act(|hand, _| hand.cancel());
        table.release(1);
        assert_eq!(table.editor.part().unwrap().selection().lines.len(), 1);
        table.press(1, Button::Left, [20.0, 20.0]);
        table.release(1);
        assert!(table.editor.part().unwrap().selection().is_empty());
    }
}
