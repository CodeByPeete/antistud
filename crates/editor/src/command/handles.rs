use mesh::{Matrix, Placement, Vector};
use tools::pivot::Spot;
use tools::{Axes, SnapSize};

use super::Action::{Choose, Edit, Look};
use super::{Command, Group, always, has_part, has_selection};
use crate::{Act, Editor, Handle, Problem, Viewing};

/// Chooses what dragging does.
macro_rules! acts {
    ($act:ident) => {
        Choose { is_on: |viewing| viewing.act == Act::$act, choose: |editor, viewing| act(editor, viewing, Act::$act) }
    };
}

/// Puts the pivot on something near it.
macro_rules! near {
    ($spot:ident) => {
        Edit(|editor, _| editor.move_pivot(Spot::$spot))
    };
}

table! {
    Handles;
    "act-select" "Select" ["Select Mode"] ["1"] always, acts!(Select);
    "act-move" "Move" ["Move Mode"] ["2"] always, acts!(Move);
    "act-rotate" "Rotate" ["Rotate Mode"] ["3"] always, acts!(Rotate);
    "act-scale" "Scale" ["Scale Mode"] ["4"] always, acts!(Scale);
    "act-all" "Move, rotate and scale" ["Combined Mode"] ["C"] always, acts!(All);
    "move-now" "Move with the pointer" [] ["G"] has_selection,
        Edit(|editor, viewing| follow_pointer(editor, viewing, Act::Move, Handle::Move(Axes::ALL)));
    "rotate-now" "Rotate with the pointer" [] ["R"] has_selection,
        Edit(|editor, viewing| follow_pointer(editor, viewing, Act::Rotate, Handle::Turn(Axes::ALL)));
    "scale-now" "Scale with the pointer" [] ["S"] has_selection,
        Edit(|editor, viewing| follow_pointer(editor, viewing, Act::Scale, Handle::Scale(Axes::ALL)));
    "only-x" "Only along x" [] ["X"] Editor::is_dragging, Edit(|editor, _| limit(editor, X));
    "only-y" "Only along y" [] ["Y"] Editor::is_dragging, Edit(|editor, _| limit(editor, Y));
    "only-z" "Only along z" [] ["Z"] Editor::is_dragging, Edit(|editor, _| limit(editor, Z));
    "not-x" "Along y and z" [] ["Ctrl+Shift+X"] Editor::is_dragging, Edit(|editor, _| limit(editor, YZ));
    "not-y" "Along x and z" [] ["Ctrl+Shift+Y"] Editor::is_dragging, Edit(|editor, _| limit(editor, XZ));
    "not-z" "Along x and y" [] ["Ctrl+Shift+Z"] Editor::is_dragging, Edit(|editor, _| limit(editor, XY));
    "step-x" "Arrow keys along x" ["Mode X"] ["F6"] always, choose!(|viewing| viewing.handling.axes => X);
    "step-y" "Arrow keys along y" ["Mode Y"] ["F7"] always, choose!(|viewing| viewing.handling.axes => Y);
    "step-z" "Arrow keys along z" ["Mode Z"] ["F8"] always, choose!(|viewing| viewing.handling.axes => Z);
    "step-xy" "Arrow keys along x and y" ["Mode XY"] ["F9"] always, choose!(|viewing| viewing.handling.axes => XY);
    "step-xz" "Arrow keys along x and z" ["Mode XZ"] ["F10"] always, choose!(|viewing| viewing.handling.axes => XZ);
    "step-yz" "Arrow keys along y and z" ["Mode YZ"] ["F11"] always, choose!(|viewing| viewing.handling.axes => YZ);
    "step-xyz" "Arrow keys along all axes" ["Mode XYZ"] ["F12"] always,
        choose!(|viewing| viewing.handling.axes => Axes::ALL);
    "step-forward" "One step forward" [] ["ArrowUp", "ArrowRight"] has_selection,
        Edit(|editor, viewing| step(editor, viewing, true, false));
    "step-back" "One step back" [] ["ArrowDown", "ArrowLeft"] has_selection,
        Edit(|editor, viewing| step(editor, viewing, false, false));
    "copy-forward" "Copy one step forward" [] ["Ctrl+ArrowUp", "Ctrl+ArrowRight"] has_selection,
        Edit(|editor, viewing| step(editor, viewing, true, true));
    "copy-back" "Copy one step back" [] ["Ctrl+ArrowDown", "Ctrl+ArrowLeft"] has_selection,
        Edit(|editor, viewing| step(editor, viewing, false, true));
    "snap-fine" "Fine steps" ["Fine"] [] always, choose!(|viewing| viewing.snap.size => SnapSize::Fine);
    "snap-medium" "Medium steps" ["Medium"] [] always, choose!(|viewing| viewing.snap.size => SnapSize::Medium);
    "snap-coarse" "Coarse steps" ["Coarse"] [] always, choose!(|viewing| viewing.snap.size => SnapSize::Coarse);
    "snap-plate" "Steps from plate to plate" ["Plate (Y = 8 LDU, XZ = 10 LDU)"] [] always,
        choose!(|viewing| viewing.snap.size => SnapSize::Plate);
    "usual-steps" "Usual steps of this size" ["Default Values for"] [] always,
        Look(|viewing| viewing.snap.reset(viewing.snap.size));
    "handles-follow" "Handles follow the selection" ["Reset manipulator"] ["Shift+R"] has_part,
        Edit(|editor, _| editor.set_pivot(None));
    "handles-to-middle" "Handles to the middle of the selection"
        ["Move the Manipulator to the Average Point of the Selection"] ["A"] has_part,
        Edit(|editor, _| editor.set_pivot(Some(Placement { offset: editor.middle(), ..editor.pivot() })));
    "handles-to-origin" "Handles to the origin" ["Move the Manipulator to Origin"] [] has_part,
        Edit(|editor, _| editor.set_pivot(Some(Placement { offset: Vector::ZERO, ..editor.pivot() })));
    "handles-to-axes" "Turn the handles to the axes of the part" ["Orientate the Manipulator to World"] [] has_part,
        Edit(|editor, _| editor.set_pivot(Some(Placement::at(editor.pivot().offset))));
    "reverse-x" "Turn the x handle round" ["Reverse the Manipulator X Axis"] [] has_part,
        Edit(|editor, _| turn(editor, |[x, y, z]| [-x, y, z]));
    "reverse-y" "Turn the y handle round" ["Reverse the Manipulator Y Axis"] [] has_part,
        Edit(|editor, _| turn(editor, |[x, y, z]| [x, -y, z]));
    "reverse-z" "Turn the z handle round" ["Reverse the Manipulator Z Axis"] [] has_part,
        Edit(|editor, _| turn(editor, |[x, y, z]| [x, y, -z]));
    "swap-xy" "Swap the x and y handles" ["Swap the Manipulator X/Y Axes"] [] has_part,
        Edit(|editor, _| turn(editor, |[x, y, z]| [y, x, z]));
    "swap-xz" "Swap the x and z handles" ["Swap the Manipulator X/Z Axes"] [] has_part,
        Edit(|editor, _| turn(editor, |[x, y, z]| [z, y, x]));
    "swap-yz" "Swap the y and z handles" ["Swap the Manipulator Y/Z Axes"] [] has_part,
        Edit(|editor, _| turn(editor, |[x, y, z]| [x, z, y]));
    "handles-to-point" "Handles to the nearest point" ["Move the Manipulator to the Nearest Vertex"] [] has_part,
        near!(Point);
    "handles-to-edge" "Handles to the nearest edge" ["Move the Manipulator to the Nearest Edge"] [] has_part,
        near!(Edge);
    "handles-to-face" "Handles to the nearest surface" ["Move the Manipulator to the Nearest Face"] [] has_part,
        near!(Face);
    "handles-like-point" "Turn the handles like the surfaces at the nearest point"
        ["Adjust the Manipulator to the Nearest Vertex Normal"] [] has_part, near!(PointNormal);
    "handles-toward-point" "Turn the handles from the origin to the nearest point"
        ["Adjust the Manipulator to the Nearest Vertex Position Normal"] [] has_part, near!(PointDirection);
    "handles-like-edge" "Turn the handles like the surfaces at the nearest edge"
        ["Adjust the Manipulator to the Nearest Edge Normal"] [] has_part, near!(EdgeNormal);
    "handles-like-face" "Turn the handles like the nearest surface"
        ["Adjust the Manipulator to the Nearest Face Normal"] [] has_part, near!(FaceNormal);
    "handles-to-subpart" "Handles to the selected subpart"
        ["Move the Manipulator to the Origin of a selected Subfile"] [] has_subpart,
        Edit(|editor, _| editor.set_pivot_on_subpart());
    "subpart-to-handles" "Selected subpart to the handles" ["Move a selected Subfile to the Manipulator"] [] has_subpart,
        Edit(|editor, _| put_subpart(editor, true));
    "unscaled-subpart-to-handles" "Selected subpart to the handles, without its scale"
        ["Move a selected Subfile to the Manipulator (hold Ctrl to reset the scaling)"] [] has_subpart,
        Edit(|editor, _| put_subpart(editor, false));
    "look-along-handles" "Look along the handles" ["Move the Camera to the Manipulator Position"] [] has_part,
        Edit(look_along);
    "turn-around-surface" "Turn the view around the surface behind the handles" ["Adjust the Rotation Center"] []
        has_part, Edit(turn_around_surface);
    "move-neighbours" "Neighbours follow" ["Move Adjacent Data"] ["B"] always,
        choose!(|viewing| viewing.handling.takes_neighbours);
    "keep-neighbours" "Neighbours also follow after pasting"
        ["Automatically disable \"Move Adjacent Data\" on paste"] [] always,
        choose!(|viewing| viewing.handling.keeps_neighbours);
    "global-axes" "Handles along the axes of the part" ["Global", "Local"] [] always,
        choose!(|viewing| viewing.handling.is_global);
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
    Ok(())
}

/// Lets what is selected follow the pointer without a pressed button.
fn follow_pointer(editor: &mut Editor, viewing: &mut Viewing, what: Act, handle: Handle) -> Result<(), Problem> {
    editor.writable()?;
    act(editor, viewing, what)?;
    if viewing.handling.is_global {
        editor.set_pivot(Some(viewing.handling.pivot(editor.pivot())))?;
        viewing.handling.is_global = false;
    }
    editor.grab(viewing)?;
    editor.follow_pointer(handle);
    Ok(())
}

/// Lets what follows the pointer move only on some axes. Nothing can turn around two at once.
fn limit(editor: &mut Editor, axes: Axes) -> Result<(), Problem> {
    let handle = editor.instant();
    let handle = handle.filter(|handle| axes.each().count() == 1 || !matches!(handle, Handle::Turn(_)));
    handle.into_iter().for_each(|handle| editor.follow_pointer(handle.on(axes)));
    Ok(())
}

/// Moves what is selected, or copies of it, by one step on the axes of the arrow keys.
fn step(editor: &mut Editor, viewing: &mut Viewing, forward: bool, copies: bool) -> Result<(), Problem> {
    let toward = -viewing.eye().camera.orientation[2];
    let motion = viewing.act.step(viewing.handling.working_axes(), forward, &viewing.snap, toward);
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
