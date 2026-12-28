use mesh::Vector;

use super::{Action, Command, Done, Group, Request};
use crate::{Direction, FaceStyle, LineStyle, TextSide, USUAL_SCALE, ViewCount, Viewing, Viewpoint};

/// How far a key moves the picture, in pixels.
const PAN: f64 = 100.0;

/// A command that only changes how the user looks at parts.
macro_rules! view {
    ($id:literal, $title:literal, [$($formerly:literal),*], [$($key:literal),*], |$viewing:ident| $change:expr) => {
        Command {
            id: $id,
            title: $title,
            formerly: &[$($formerly),*],
            group: Group::View,
            keys: &[$($key),*],
            ready: |_| true,
            action: Action::Do(|_, $viewing| {
                $change;
                Ok(Done::default())
            }),
            on: None,
        }
    };
}

/// Commands of a group that change whether something is so.
macro_rules! switches {
    ($group:expr; $(($id:literal, $title:literal, [$($formerly:literal),*], [$($key:literal),*], |$viewing:ident| $place:expr),)*) => {
        pub(super) const SWITCHES: &[Command] = &[$(
            Command {
                group: $group,
                on: Some(|$viewing| $place),
                ..view!($id, $title, [$($formerly),*], [$($key),*], |$viewing| {
                    let on = &mut $place;
                    *on = !*on;
                })
            },
        )*];
    };
}

/// A command of a group that chooses one of several things: `|viewing| place => value`.
macro_rules! choice {
    ($group:expr, $id:literal, $title:literal, [$($formerly:literal),*], [$($key:literal),*], |$viewing:ident| $place:expr => $value:expr) => {
        Command {
            group: $group,
            on: Some(|$viewing| $place == $value),
            ..view!($id, $title, [$($formerly),*], [$($key),*], |$viewing| $place = $value)
        }
    };
}

fn pan(viewing: &mut Viewing, right: f64, down: f64) {
    let camera = viewing.eye().camera.panned(right * PAN, down * PAN);
    viewing.look(viewing.active, camera);
}

pub(super) const COMMANDS: &[Command] = &[
    view!("view-front", "Look from the front", ["Front", "Viewing Angles"], ["Ctrl+Numpad2"], |viewing| viewing
        .eye_mut()
        .look_from(Viewpoint::Front)),
    view!("view-back", "Look from the back", ["Back", "Viewing Angles"], ["Ctrl+Numpad8"], |viewing| viewing
        .eye_mut()
        .look_from(Viewpoint::Back)),
    view!("view-left", "Look from the left", ["Left", "Viewing Angles"], ["Ctrl+Numpad4"], |viewing| viewing
        .eye_mut()
        .look_from(Viewpoint::Left)),
    view!("view-right", "Look from the right", ["Right", "Viewing Angles"], ["Ctrl+Numpad6"], |viewing| viewing
        .eye_mut()
        .look_from(Viewpoint::Right)),
    view!("view-top", "Look from above", ["Top", "Viewing Angles"], ["Ctrl+Numpad5"], |viewing| viewing
        .eye_mut()
        .look_from(Viewpoint::Top)),
    view!("view-bottom", "Look from below", ["Bottom", "Viewing Angles"], ["Ctrl+Numpad0"], |viewing| viewing
        .eye_mut()
        .look_from(Viewpoint::Bottom)),
    view!(
        "view-corner",
        "Look from the next corner",
        ["2/3", "Camera 2/3-Perspective", "Viewing Angles"],
        ["Ctrl+Numpad3"],
        |viewing| {
            let eye = viewing.eye_mut();
            eye.look_from(Viewpoint::next_corner(Viewpoint::of(&eye.camera)));
        }
    ),
    view!("zoom-in", "Larger", ["Zoom-In"], ["+", "="], |viewing| viewing.zoom(viewing.active, 1.0)),
    view!("zoom-out", "Smaller", ["Zoom-Out"], ["-"], |viewing| viewing.zoom(viewing.active, -1.0)),
    view!("fit-view", "Show the whole part", ["Zoom to Fit"], ["Home"], |viewing| viewing.eye_mut().needs_fit = true),
    view!("reset-view", "Back to the origin at the usual size", ["Reset View"], ["Ctrl+R"], |viewing| {
        let mut camera = viewing.eye().camera;
        (camera.centre, camera.scale) = (Vector::ZERO, USUAL_SCALE);
        viewing.look(viewing.active, camera);
    }),
    view!("pan-left", "Move the picture left", ["Translate"], ["Alt+ArrowLeft"], |viewing| pan(viewing, -1.0, 0.0)),
    view!("pan-right", "Move the picture right", ["Translate"], ["Alt+ArrowRight"], |viewing| pan(viewing, 1.0, 0.0)),
    view!("pan-up", "Move the picture up", ["Translate"], ["Alt+ArrowUp"], |viewing| pan(viewing, 0.0, -1.0)),
    view!("pan-down", "Move the picture down", ["Translate"], ["Alt+ArrowDown"], |viewing| pan(viewing, 0.0, 1.0)),
    view!("one-view", "One view", [], [], |viewing| viewing.arrange(ViewCount::One)),
    view!("two-views", "Two views", [], [], |viewing| viewing.arrange(ViewCount::Two)),
    view!("four-views", "Four views", [], [], |viewing| viewing.arrange(ViewCount::Four)),
    view!("four-views-text-beside", "Four views, text beside", [], [], |viewing| {
        viewing.arrange(ViewCount::Four);
        viewing.places.put_text(TextSide::Right);
    }),
    view!("split-below", "New view below", ["Split horizontally", "View Actions"], [], |viewing| viewing
        .split(Direction::Down)),
    view!("split-beside", "New view beside", ["Split vertically", "View Actions"], [], |viewing| viewing
        .split(Direction::Across)),
    view!("turn-split", "Turn this view and its neighbour", ["Rotate clockwise", "View Actions"], [], |viewing| {
        viewing.layout.turn(viewing.active)
    }),
    view!("close-view", "Close the view", ["Close View"], ["Q"], |viewing| viewing.close()),
    view!("open-views", "Show the part", ["Open a new 3D view"], [], |viewing| viewing.places.views = true),
    view!("next-unit", "Change the unit", [], [], |viewing| viewing.unit = viewing.unit.next()),
    view!("text-below", "Text below", [], [], |viewing| viewing.places.put_text(TextSide::Below)),
    view!("text-left", "Text on the left", ["Text and 3D editor arrangement"], [], |viewing| viewing
        .places
        .put_text(TextSide::Left)),
    view!("text-right", "Text on the right", ["Text and 3D editor arrangement"], [], |viewing| viewing
        .places
        .put_text(TextSide::Right)),
    view!("more-views", "More room for the views", ["Expand Area"], [], |viewing| viewing.places.share_text(0.05)),
    view!("more-text", "More room for the text", ["Expand Area"], [], |viewing| viewing.places.share_text(0.95)),
    view!("same-room", "Same room for views and text", ["Reset Area"], [], |viewing| viewing.places.share_text(0.5)),
    Command {
        id: "save-layout",
        title: "Save this layout",
        formerly: &[],
        group: Group::View,
        keys: &[],
        ready: |_| true,
        action: Action::Do(|_, _| Ok(Done::asked(Request::SaveLayout))),
        on: None,
    },
    Command {
        id: "convert-units",
        title: "Unit converter",
        formerly: &["Unit Converter"],
        group: Group::View,
        keys: &[],
        ready: |_| true,
        action: Action::Do(|_, _| Ok(Done::asked(Request::ConvertUnits))),
        on: None,
    },
    view!("faces-own", "Faces: own colours", ["No Backface Culling"], [], |viewing| viewing.eye_mut().display.faces =
        FaceStyle::Own),
    view!("faces-random", "Faces: random colours", ["Random Colours"], [], |viewing| viewing.eye_mut().display.faces =
        FaceStyle::RandomShapes),
    view!("faces-random-subparts", "Faces: random colours for subparts", ["Random Colours"], [], |viewing| viewing
        .eye_mut()
        .display
        .faces =
        FaceStyle::RandomSubparts),
    view!("faces-sides", "Faces: front and back", ["Green Frontfaces / Red Backfaces"], [], |viewing| viewing
        .eye_mut()
        .display
        .faces =
        FaceStyle::Sides),
    view!("faces-marked-back", "Faces: back in red", ["Red Backfaces"], [], |viewing| viewing
        .eye_mut()
        .display
        .faces =
        FaceStyle::MarkedBack),
    view!("faces-fronts", "Faces: fronts only", ["Real Backface Culling"], [], |viewing| viewing
        .eye_mut()
        .display
        .faces =
        FaceStyle::FrontOnly),
    view!("faces-flatness", "Faces: flatness", ["Coplanarity Heatmap"], [], |viewing| viewing
        .eye_mut()
        .display
        .faces = FaceStyle::Flatness),
    view!("faces-bulges", "Faces: bends", ["Convexity Heatmap"], [], |viewing| viewing.eye_mut().display.faces =
        FaceStyle::Bulges),
    view!(
        "faces-real",
        "Faces: as in reality",
        ["BFC + TEXMAP / Materials (LDraw Standard)", "Real Preview"],
        [],
        |viewing| viewing.eye_mut().display.faces = FaceStyle::Real
    ),
    view!("faces-wireframe", "Faces: wireframe", ["Wireframe"], [], |viewing| viewing.eye_mut().display.faces =
        FaceStyle::Wireframe),
    view!("lines-as-seen", "Lines: as seen", ["Show Lines [Type 2]"], [], |viewing| viewing.eye_mut().display.lines =
        LineStyle::AsSeen),
    view!("lines-all", "Lines: all", ["Show All"], [], |viewing| viewing.eye_mut().display.lines = LineStyle::All),
    view!("lines-edges", "Lines: no conditional lines", ["Show Lines [Type 2]"], [], |viewing| viewing
        .eye_mut()
        .display
        .lines =
        LineStyle::Edges),
    view!("lines-conditional", "Lines: how conditional lines were seen", ["Special Cond. Line Mode"], [], |viewing| {
        viewing.eye_mut().display.lines = LineStyle::Conditional
    }),
    view!("lines-black", "Lines: black", ["Use Always Black Lines"], [], |viewing| viewing.eye_mut().display.lines =
        LineStyle::Black),
    view!("lines-none", "Lines: none", ["Hide All"], [], |viewing| viewing.eye_mut().display.lines = LineStyle::Hidden),
];

pub(super) use {choice, switches, view};

switches! {
    Group::View;
    ("left-side", "Left side", [], [], |viewing| viewing.places.left),
    ("right-side", "Right side", [], [], |viewing| viewing.places.right),
    ("text-panel", "Text", [], [], |viewing| viewing.places.text),
    ("lock-direction", "Lock the direction", ["Lock Rotation"], [], |viewing| viewing.eyes[viewing.active].is_locked),
    ("keep-part", "Keep this part in the view", ["Lock File on View"], [], |viewing| viewing.eyes[viewing.active].stays),
    ("share-position", "Move all views together", ["Synchronise...", "Viewport Translation"], [], |viewing| viewing.shared.position),
    ("share-zoom", "Zoom all views together", ["Synchronise...", "Zoom"], [], |viewing| viewing.shared.zoom),
    ("swap-mouse-buttons", "Turn with the right mouse button", ["Mouse button layout"], [], |viewing| viewing.mouse.swaps_buttons),
    ("invert-wheel", "Zoom in by turning the wheel away", ["Invert Wheel Zoom Direction"], [], |viewing| viewing.mouse.inverts_wheel),
    ("scroll-at-borders", "Move the picture at the borders", ["Translate the 3D view by moving the cursor to the view border"], [], |viewing| viewing.mouse.scrolls_at_borders),
    ("show-points", "Points", ["Vertices"], [], |viewing| viewing.eyes[viewing.active].display.points),
    ("show-covered-points", "Hidden points", ["Hidden Vertices"], [], |viewing| viewing.eyes[viewing.active].display.covered_points),
    ("show-control-points", "Control points", ["Conditional Control Point Vertices"], [], |viewing| viewing.eyes[viewing.active].display.control_points),
    ("show-light", "Light", ["Lights"], [], |viewing| viewing.eyes[viewing.active].display.lit),
    ("show-smooth", "Smooth shading", ["Smooth Shading"], [], |viewing| viewing.eyes[viewing.active].display.smooth),
    ("show-borders", "Mesh lines", ["Mesh Lines"], [], |viewing| viewing.eyes[viewing.active].display.borders),
    ("show-inner-borders", "Mesh lines of subparts", ["Subfile Mesh Lines"], [], |viewing| viewing.eyes[viewing.active].display.inner_borders),
    ("show-logos", "Stud logo", ["Stud Logo"], [], |viewing| viewing.eyes[viewing.active].display.logos),
    ("show-empty-subparts", "Subparts that can't be found", ["Empty Subfiles"], [], |viewing| viewing.eyes[viewing.active].display.empty_subparts),
    ("show-pictures", "Pictures", ["Background Image"], [], |viewing| viewing.eyes[viewing.active].display.pictures),
    ("show-floor", "Baseplate", [], [], |viewing| viewing.eyes[viewing.active].display.floor),
    ("show-grid", "Grid", ["Toggle Grid"], ["Ctrl+G"], |viewing| viewing.eyes[viewing.active].display.grid),
    ("show-space-grid", "Grid in space", ["Toggle Grid (3D)"], ["Ctrl+Shift+G"], |viewing| viewing.eyes[viewing.active].display.space_grid),
    ("show-origin", "Origin", ["Origin"], [], |viewing| viewing.eyes[viewing.active].display.origin),
    ("show-axes", "Axes", ["XYZ-Axis"], [], |viewing| viewing.eyes[viewing.active].display.axes),
    ("show-axes-in-middle", "Axes in the middle", ["Center Axis"], [], |viewing| viewing.eyes[viewing.active].display.axes_in_middle),
    ("show-axis-letters", "Letters at the axes", ["Axis Label"], [], |viewing| viewing.eyes[viewing.active].display.axis_letters),
    ("show-rulers", "Rulers", ["Toggle Ruler"], ["Ctrl+L"], |viewing| viewing.eyes[viewing.active].display.rulers),
    ("show-stereo", "For glasses in red and cyan", ["Anaglyph 3D"], [], |viewing| viewing.eyes[viewing.active].display.stereo),
}
