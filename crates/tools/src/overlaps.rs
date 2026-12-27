use ldraw::{Edit, Placed, Point};
use mesh::Vector;
use mesh::crossing::meets;

use crate::crossing::for_neighbours;
use crate::settings::{choice, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};
use crate::{Scope, Selection};

choice! {
    /// Which surfaces are compared with each other.
    pub enum Compared {
        /// All of them.
        Everything = "everything", "All with each other";
        /// The selected ones with all of the part.
        Against = "against", "Selected ones with all";
        /// The selected ones.
        Among = "among", "Selected ones with each other";
    }
}

settings! {
    /// Selects surfaces that lie on each other, go through each other or touch without sharing an edge.
    pub struct FindOverlaps {
        /// Which surfaces are compared.
        compare: Compared = Compared::Everything, "Compare", Compared::KIND, "Those with a common edge never count.";
    }
}

impl Operation for FindOverlaps {
    const ID: &'static str = "find-overlaps";
    const TITLE: &'static str = "Find overlapping faces";
    const SECTION: Section = Section::Clean;
    const FORMERLY: &'static [&'static str] = &["Overlapping surfaces finder"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let shapes = input.flattened().shapes;
        let is_selected = |placed: &Placed| input.is_in(Scope::Selection, placed);
        let faces = shapes.iter().filter(|placed| placed.shape.kind().is_face());
        let faces: Vec<&Placed> = faces.filter(|face| self.compare != Compared::Among || is_selected(face)).collect();
        if self.compare != Compared::Everything && !faces.iter().any(|face| is_selected(face)) {
            return Err(Refusal::NeedsSelection("surfaces".into()));
        }
        let points: Vec<&[Point]> = faces.iter().map(|face| face.shape.points()).collect();
        let corners = |at: usize| points[at].iter().map(|point| point.real()).collect::<Vec<Vector>>();
        let mut is_found = vec![false; faces.len()];
        for_neighbours(&points, input.progress, |face, other| {
            let is_asked = self.compare != Compared::Against || is_selected(faces[face]) || is_selected(faces[other]);
            if is_asked && meets(&corners(face), &corners(other)) {
                is_found[face] = true;
                is_found[other] = true;
            }
        });
        let mut selection = Selection::default();
        for (face, _) in faces.iter().zip(&is_found).filter(|(_, is_found)| **is_found) {
            match face.inside {
                Some(at) => _ = selection.inside.insert((face.line, at)),
                None => _ = selection.lines.insert(face.line),
            }
        }
        let count = Count::new(selection.len(), "overlapping face", "overlapping faces");
        Ok(Output { edit: Edit::default(), select: Select::These(selection), counts: vec![count], ..Output::default() })
    }
}
