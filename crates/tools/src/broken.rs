use ldraw::{Change, Fault, Line, Meaning};

use crate::draft::Draft;
use crate::settings::settings;
use crate::tool::{Count, Input, Operation, Output, Refusal, Section};

settings! {
    /// Removes shapes that are only a point or a line, and makes triangles of quads with only three corners.
    pub struct RemoveBroken {}
}

impl Operation for RemoveBroken {
    const ID: &'static str = "remove-broken";
    const TITLE: &'static str = "Remove broken shapes";
    const SECTION: Section = Section::Clean;
    const FORMERLY: &'static [&'static str] = &["Remove identical vertices"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        // A line that was written with both ends at the same point isn't even read as a shape.
        let is_point = |line: &&_| matches!(Line::meaning(line), Meaning::Faulty(Fault::SameEnds));
        let points = input.document.lines().map(AsRef::as_ref).filter(is_point);
        let points: Vec<_> = points.map(|line| Change::Remove(line.id())).collect();
        let count = draft.clean_all() + points.len();
        let mut edit = draft.finish();
        edit.changes.extend(points);
        let counts = vec![Count::new(count, "shape removed or mended", "shapes removed or mended")];
        Ok(Output { edit, counts, ..Output::default() })
    }
}
