use ldraw::{Change, Fault, Line, Meaning};

use crate::draft::Draft;
use crate::settings::settings;
use crate::tool::{Input, Operation, Output, Refusal, Select};

settings! {
    /// Removes shapes that are only a point or a line, and makes triangles of quads with only three corners.
    pub struct RemoveBroken {}
}

impl Operation for RemoveBroken {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        // A line that was written with both ends at the same point isn't even read as a shape.
        let is_point = |line: &&_| matches!(Line::meaning(line), Meaning::Faulty(Fault::SameEnds));
        let points = input.document.lines().map(AsRef::as_ref).filter(is_point);
        draft.others = points.map(|line| Change::Remove(line.id())).collect();
        let count = draft.clean_all() + draft.others.len();
        Ok(draft.finish(Select::Same).count(count, "shape removed or mended", "shapes removed or mended"))
    }
}
