use mesh::{Matrix, Placement, Vector};
use tools::Axes;
use tools::pivot::Spot;

use super::view::{choice, switches, view};
use super::{Action, Command, Done, Group, always, has_part, has_selection};
use crate::{Act, Editor, Handle, Motion, Problem, SnapSize, Viewing};

/// A command for the handles that works if `$ready` is so.
macro_rules! handles {
    ($ready:expr, $id:literal, $title:literal, [$($formerly:literal),*], [$($key:literal),*], |$editor:pat_param, $viewing:pat_param| $change:expr) => {
        Command {
            id: $id,
            title: $title,
            formerly: &[$($formerly),*],
            group: Group::Handles,
            keys: &[$($key),*],
            ready: $ready,
            action: Action::Do(|$editor, $viewing| $change.map(|()| Done::default())),
            on: None,
        }
    };
}

/// Chooses what dragging does.
macro_rules! act {
    ($id:literal, $title:literal, $formerly:literal, $key:literal, $act:ident) => {
        Command {
            on: Some(|viewing| viewing.act == Act::$act),
            ..handles!(always, $id, $title, [$formerly], [$key], |editor, viewing| act(editor, viewing, Act::$act))
        }
    };
}

/// Lets what follows the pointer move only on some axes.
macro_rules! only {
    ($id:literal, $title:literal, $key:literal, $axes:expr) => {
        handles!(Editor::is_dragging, $id, $title, [], [$key], |_, viewing| limit(viewing, $axes))
    };
}

/// Chooses the axes for the arrow keys.
macro_rules! keys {
    ($id:literal, $title:literal, $formerly:literal, $key:literal, $axes:expr) => {
        choice!(Group::Handles, $id, $title, [$formerly], [$key], |viewing| viewing.handling.axes => $axes)
    };
}

/// Chooses how far steps go.
macro_rules! snap {
    ($id:literal, $title:literal, $formerly:literal, $size:ident) => {
        choice!(Group::Handles, $id, $title, [$formerly], [], |viewing| viewing.snap.size => SnapSize::$size)
    };
}

/// Puts the pivot on something near it.
macro_rules! near {
    ($id:literal, $title:literal, $formerly:literal, $spot:ident) => {
        handles!(has_part, $id, $title, [$formerly], [], |editor, _| editor.move_pivot(Spot::$spot))
    };
}

/// Exchanges the axes of the pivot.
macro_rules! turn {
    ($id:literal, $title:literal, $formerly:literal, $change:expr) => {
        handles!(has_part, $id, $title, [$formerly], [], |editor, _| turn(editor, $change))
    };
}

pub(super) const COMMANDS: &[Command] = &[
    act!("act-select", "Select", "Select Mode", "1", Select),
    act!("act-move", "Move", "Move Mode", "2", Move),
    act!("act-rotate", "Rotate", "Rotate Mode", "3", Rotate),
    act!("act-scale", "Scale", "Scale Mode", "4", Scale),
    act!("act-all", "Move, rotate and scale", "Combined Mode", "C", All),
    handles!(has_selection, "move-now", "Move with the pointer", [], ["G"], |editor, viewing| {
        follow_pointer(editor, viewing, Act::Move, Handle::Move(Axes::ALL))
    }),
    handles!(has_selection, "rotate-now", "Rotate with the pointer", [], ["R"], |editor, viewing| {
        follow_pointer(editor, viewing, Act::Rotate, Handle::Turn(Axes::ALL))
    }),
    handles!(has_selection, "scale-now", "Scale with the pointer", [], ["S"], |editor, viewing| {
        follow_pointer(editor, viewing, Act::Scale, Handle::Scale(Axes::ALL))
    }),
    only!("only-x", "Only along x", "X", X),
    only!("only-y", "Only along y", "Y", Y),
    only!("only-z", "Only along z", "Z", Z),
    only!("not-x", "Along y and z", "Ctrl+Shift+X", YZ),
    only!("not-y", "Along x and z", "Ctrl+Shift+Y", XZ),
    only!("not-z", "Along x and y", "Ctrl+Shift+Z", XY),
    keys!("step-x", "Arrow keys along x", "Mode X", "F6", X),
    keys!("step-y", "Arrow keys along y", "Mode Y", "F7", Y),
    keys!("step-z", "Arrow keys along z", "Mode Z", "F8", Z),
    keys!("step-xy", "Arrow keys along x and y", "Mode XY", "F9", XY),
    keys!("step-xz", "Arrow keys along x and z", "Mode XZ", "F10", XZ),
    keys!("step-yz", "Arrow keys along y and z", "Mode YZ", "F11", YZ),
    keys!("step-xyz", "Arrow keys along all axes", "Mode XYZ", "F12", Axes::ALL),
    handles!(has_selection, "step-forward", "One step forward", [], ["ArrowUp", "ArrowRight"], |editor, viewing| {
        step(editor, viewing, true, false)
    }),
    handles!(has_selection, "step-back", "One step back", [], ["ArrowDown", "ArrowLeft"], |editor, viewing| {
        step(editor, viewing, false, false)
    }),
    handles!(
        has_selection,
        "copy-forward",
        "Copy one step forward",
        [],
        ["Ctrl+ArrowUp", "Ctrl+ArrowRight"],
        |editor, viewing| { step(editor, viewing, true, true) }
    ),
    handles!(
        has_selection,
        "copy-back",
        "Copy one step back",
        [],
        ["Ctrl+ArrowDown", "Ctrl+ArrowLeft"],
        |editor, viewing| { step(editor, viewing, false, true) }
    ),
    snap!("snap-fine", "Fine steps", "Fine", Fine),
    snap!("snap-medium", "Medium steps", "Medium", Medium),
    snap!("snap-coarse", "Coarse steps", "Coarse", Coarse),
    snap!("snap-plate", "Steps from plate to plate", "Plate (Y = 8 LDU, XZ = 10 LDU)", Plate),
    handles!(always, "usual-steps", "Usual steps of this size", ["Default Values for"], [], |_, viewing| {
        viewing.snap.reset(viewing.snap.size);
        Ok(())
    }),
    handles!(
        has_part,
        "handles-follow",
        "Handles follow the selection",
        ["Reset manipulator"],
        ["Shift+R"],
        |editor, _| { editor.set_pivot(None) }
    ),
    handles!(
        has_part,
        "handles-to-middle",
        "Handles to the middle of the selection",
        ["Move the Manipulator to the Average Point of the Selection"],
        ["A"],
        |editor, _| put(editor, |editor, pivot| Placement { offset: editor.middle(), ..pivot })
    ),
    handles!(
        has_part,
        "handles-to-origin",
        "Handles to the origin",
        ["Move the Manipulator to Origin"],
        [],
        |editor, _| { put(editor, |_, pivot| Placement { offset: Vector::ZERO, ..pivot }) }
    ),
    handles!(
        has_part,
        "handles-to-axes",
        "Turn the handles to the axes of the part",
        ["Orientate the Manipulator to World"],
        [],
        |editor, _| put(editor, |_, pivot| Placement::at(pivot.offset))
    ),
    turn!("reverse-x", "Turn the x handle round", "Reverse the Manipulator X Axis", |[x, y, z]| [-x, y, z]),
    turn!("reverse-y", "Turn the y handle round", "Reverse the Manipulator Y Axis", |[x, y, z]| [x, -y, z]),
    turn!("reverse-z", "Turn the z handle round", "Reverse the Manipulator Z Axis", |[x, y, z]| [x, y, -z]),
    turn!("swap-xy", "Swap the x and y handles", "Swap the Manipulator X/Y Axes", |[x, y, z]| [y, x, z]),
    turn!("swap-xz", "Swap the x and z handles", "Swap the Manipulator X/Z Axes", |[x, y, z]| [z, y, x]),
    turn!("swap-yz", "Swap the y and z handles", "Swap the Manipulator Y/Z Axes", |[x, y, z]| [x, z, y]),
    near!("handles-to-point", "Handles to the nearest point", "Move the Manipulator to the Nearest Vertex", Point),
    near!("handles-to-edge", "Handles to the nearest edge", "Move the Manipulator to the Nearest Edge", Edge),
    near!("handles-to-face", "Handles to the nearest surface", "Move the Manipulator to the Nearest Face", Face),
    near!(
        "handles-like-point",
        "Turn the handles like the surfaces at the nearest point",
        "Adjust the Manipulator to the Nearest Vertex Normal",
        PointNormal
    ),
    near!(
        "handles-toward-point",
        "Turn the handles from the origin to the nearest point",
        "Adjust the Manipulator to the Nearest Vertex Position Normal",
        PointDirection
    ),
    near!(
        "handles-like-edge",
        "Turn the handles like the surfaces at the nearest edge",
        "Adjust the Manipulator to the Nearest Edge Normal",
        EdgeNormal
    ),
    near!(
        "handles-like-face",
        "Turn the handles like the nearest surface",
        "Adjust the Manipulator to the Nearest Face Normal",
        FaceNormal
    ),
    handles!(
        has_subpart,
        "handles-to-subpart",
        "Handles to the selected subpart",
        ["Move the Manipulator to the Origin of a selected Subfile"],
        [],
        |editor, _| editor.set_pivot_on_subpart()
    ),
    handles!(
        has_subpart,
        "subpart-to-handles",
        "Selected subpart to the handles",
        ["Move a selected Subfile to the Manipulator"],
        [],
        |editor, _| put_subpart(editor, true)
    ),
    handles!(
        has_subpart,
        "unscaled-subpart-to-handles",
        "Selected subpart to the handles, without its scale",
        ["Move a selected Subfile to the Manipulator (hold Ctrl to reset the scaling)"],
        [],
        |editor, _| put_subpart(editor, false)
    ),
    handles!(
        has_part,
        "look-along-handles",
        "Look along the handles",
        ["Move the Camera to the Manipulator Position"],
        [],
        |editor, viewing| look_along(editor, viewing)
    ),
    handles!(
        has_part,
        "turn-around-surface",
        "Turn the view around the surface behind the handles",
        ["Adjust the Rotation Center"],
        [],
        |editor, viewing| turn_around_surface(editor, viewing)
    ),
];

switches! {
    Group::Handles;
    ("move-neighbours", "Neighbours follow", ["Move Adjacent Data"], ["B"], |viewing| viewing.handling.takes_neighbours),
    ("keep-neighbours", "Neighbours also follow after pasting", ["Automatically disable \"Move Adjacent Data\" on paste"], [], |viewing| viewing.handling.keeps_neighbours),
    ("global-axes", "Handles along the axes of the part", ["Global", "Local"], [], |viewing| viewing.handling.is_global),
}

const X: Axes = Axes([true, false, false]);
const Y: Axes = Axes([false, true, false]);
const Z: Axes = Axes([false, false, true]);
const XY: Axes = Axes([true, true, false]);
const XZ: Axes = Axes([true, false, true]);
const YZ: Axes = Axes([false, true, true]);

fn has_subpart(editor: &Editor) -> bool {
    !editor.selected_references().is_empty()
}

/// Lets dragging do something else. What is held stays where it is now.
fn act(editor: &mut Editor, viewing: &mut Viewing, act: Act) -> Result<(), Problem> {
    editor.release();
    viewing.act = act;
    viewing.adding = None;
    viewing.handling.instant = None;
    Ok(())
}

/// Lets what is selected follow the pointer without a pressed button.
fn follow_pointer(editor: &mut Editor, viewing: &mut Viewing, what: Act, handle: Handle) -> Result<(), Problem> {
    act(editor, viewing, what)?;
    if viewing.handling.is_global {
        editor.set_pivot(Some(viewing.handling.pivot(editor.pivot())))?;
        viewing.handling.is_global = false;
    }
    editor.grab(viewing)?;
    viewing.handling.instant = Some(handle);
    Ok(())
}

/// Lets what follows the pointer move only on some axes. Nothing can turn around two at once.
fn limit(viewing: &mut Viewing, axes: Axes) -> Result<(), Problem> {
    let instant = &mut viewing.handling.instant;
    if let Some(handle) = *instant
        && (axes.each().count() == 1 || !matches!(handle, Handle::Turn(_)))
    {
        *instant = Some(handle.on(axes));
    }
    Ok(())
}

/// Moves what is selected, or copies of it, by one step on the axes of the arrow keys.
fn step(editor: &mut Editor, viewing: &mut Viewing, forward: bool, copies: bool) -> Result<(), Problem> {
    let toward = -viewing.eye().camera.orientation[2];
    let motion = Motion::step(viewing.act, viewing.handling.working_axes(), forward, &viewing.snap, toward);
    let Some(motion) = motion.filter(|motion| !motion.is_nothing()) else { return Ok(()) };
    let by = motion.placement(&viewing.handling.pivot(editor.pivot()));
    if copies {
        editor.transform_copy(&by, viewing)?;
    } else {
        editor.transform(&by, viewing)?;
    }
    viewing.snap.follow(&motion);
    Ok(())
}

/// Puts the pivot where it is seen from where it was.
fn put(
    editor: &mut Editor,
    change: fn(&Editor, Placement<decimal::Decimal>) -> Placement<decimal::Decimal>,
) -> Result<(), Problem> {
    editor.set_pivot(Some(change(editor, editor.pivot())))
}

/// Exchanges the axes of the pivot.
fn turn(editor: &mut Editor, change: fn([ldraw::Point; 3]) -> [ldraw::Point; 3]) -> Result<(), Problem> {
    let pivot = editor.pivot();
    editor.set_pivot(Some(Placement { matrix: Matrix::from_columns(change(pivot.matrix.columns())), ..pivot }))
}

/// Puts the first selected subpart on the pivot, and the others along with it.
fn put_subpart(editor: &mut Editor, keeps_scale: bool) -> Result<(), Problem> {
    let first = editor.selected_references().first().map(|(line, _)| *line);
    editor.put_on_pivot(first.ok_or(Problem::NothingSelected)?, keeps_scale)
}

/// Lets all views of the part look against z of the pivot, with y downwards: from outside if z leaves a surface.
fn look_along(editor: &mut Editor, viewing: &mut Viewing) -> Result<(), Problem> {
    let pivot = viewing.handling.pivot(editor.pivot());
    let [x, _, z] = pivot.matrix.columns().map(Vector::real);
    let part = viewing.eye().part;
    for eye in viewing.eyes.iter_mut().filter(|eye| eye.part == part && !eye.is_locked) {
        eye.camera.orientation = Matrix([-x, x.cross(z), -z]);
        eye.camera.centre = pivot.offset.real();
    }
    Ok(())
}

/// Puts the surface that is seen at the handles in the middle of the views, and the handles on it if there are any.
fn turn_around_surface(editor: &mut Editor, viewing: &mut Viewing) -> Result<(), Problem> {
    let away = viewing.eye().camera.orientation[2];
    let (line, inside, at) = editor.first_surface(editor.pivot().offset.real(), away).ok_or(Problem::NothingNear)?;
    let part = viewing.eye().part;
    viewing.eyes.iter_mut().filter(|eye| eye.part == part).for_each(|eye| eye.camera.centre = at);
    if viewing.act == Act::Select { Ok(()) } else { editor.set_pivot_on(line, inside, at) }
}
