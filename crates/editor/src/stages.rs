use std::collections::{BTreeMap, BTreeSet};

use ldraw::FileKey;
use viewport::{Area, Camera, Frame, View};

use crate::{Editor, PartId, Stage, Theme, Viewing};

/// The stages of all parts that some view shows.
#[derive(Default)]
pub struct Stages(BTreeMap<PartId, Stage>);

/// One view with the stage of the part that it shows.
pub struct Shown<'a> {
    /// Its place in [`Viewing::eyes`].
    pub eye: usize,
    /// What it shows.
    pub stage: &'a Stage,
    /// How.
    pub view: View,
}

impl Stages {
    /// Brings everything up to date that some view shows. Answers with the files that have to be loaded to show the
    /// rest.
    pub fn refresh(&mut self, editor: &Editor, viewing: &Viewing) -> BTreeSet<FileKey> {
        let wanted: BTreeSet<_> = viewing.eyes.iter().filter_map(|eye| eye.part).collect();
        self.0.retain(|part, _| wanted.contains(part));
        let parts = editor.parts().iter().filter(|part| wanted.contains(&part.id()));
        parts.flat_map(|part| self.0.entry(part.id()).or_default().refresh_part(editor, part, viewing)).collect()
    }

    /// The stage of a part, if some view shows it.
    pub fn get(&self, part: PartId) -> Option<&Stage> {
        self.0.get(&part)
    }

    /// Remembers from where the parts are looked at now, see [`Stage::look_around`].
    pub fn look_around(&mut self, viewing: &Viewing, frames: &[(usize, Frame)]) {
        for (part, stage) in &mut self.0 {
            let here = frames.iter().filter(|(eye, _)| viewing.eyes[*eye].part == Some(*part));
            stage.look_around(viewing, here.map(|(_, frame)| frame.camera));
        }
    }

    /// What a view shows with some camera in some place.
    pub fn show(&self, viewing: &Viewing, theme: &Theme, eye: usize, frame: Frame) -> Option<Shown<'_>> {
        let stage = self.get(viewing.eyes[eye].part?)?;
        Some(Shown { eye, stage, view: stage.view(frame, &viewing.eyes[eye].display, viewing, theme) })
    }

    /// The view at a point of the room for all views.
    pub fn at(&self, viewing: &Viewing, room: Area, [x, y]: [f64; 2]) -> Option<Shown<'_>> {
        let (eye, frame) = viewing.frames(room).into_iter().find(|(_, frame)| frame.area.contains(x, y))?;
        self.show(viewing, &Theme::default(), eye, frame)
    }

    /// The cameras that show the whole part in the views that need it, with the areas of these views.
    pub fn fitting(&self, viewing: &Viewing, room: Area) -> Vec<(usize, Camera, Area)> {
        let frames = viewing.frames(room).into_iter().filter(|(eye, frame)| viewing.eyes[*eye].wants_fit(frame.area));
        let fit = |(eye, Frame { camera, area }): (usize, Frame)| {
            Some((eye, self.get(viewing.eyes[eye].part?)?.fitting(camera, area.width, area.height), area))
        };
        frames.filter_map(fit).collect()
    }
}
