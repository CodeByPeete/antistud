use ldraw::{Point, Shape, ShapeKind};

use crate::draft::{Draft, ShapeId};
use crate::settings::{choice, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};

choice! {
    /// What lines become.
    pub enum LineKind {
        /// Lines that only show at the outline of the part.
        Conditional = "conditional", "Conditional lines";
        /// Lines that always show.
        Plain = "plain", "Lines";
    }
}

settings! {
    /// Makes conditional lines of the selected lines, or the other way round.
    pub struct ConvertLines {
        /// What they become.
        to: LineKind = LineKind::Conditional, "Turn into", LineKind::KIND,
            "A line becomes a conditional one if exactly two surfaces meet there.";
    }
}

/// The conditional line in the place of a line: from both surfaces there it gets the first other point as a control.
fn conditional(draft: &Draft, line: ShapeId) -> Option<Shape> {
    let line = draft.get(line).filter(|piece| piece.shape.kind() == ShapeKind::Line)?;
    let &[a, b] = line.corners() else { return None };
    let faces: [ShapeId; 2] = draft.faces_between([a, b]).try_into().ok()?;
    let control = |face: ShapeId| -> Option<Point> {
        let others = draft.get(face)?.corners().iter().copied().filter(|corner| ![a, b].contains(corner));
        draft.sorted(others).first().map(|corner| draft.point(*corner))
    };
    let &[from, to] = line.shape.points() else { return None };
    Some(Shape::conditional(line.shape.colour, [from, to], [control(faces[0])?, control(faces[1])?]))
}

/// The line in the place of a conditional one.
fn plain(draft: &Draft, line: ShapeId) -> Option<Shape> {
    let shape = &draft.get(line)?.shape;
    let ends = shape.points().get(..2).filter(|_| shape.kind() == ShapeKind::Conditional)?;
    Shape::new(ShapeKind::Line, shape.colour, ends)
}

impl Operation for ConvertLines {
    const ID: &'static str = "convert-lines";
    const TITLE: &'static str = "Lines to conditional lines";
    const SECTION: Section = Section::Edges;
    const FORMERLY: &'static [&'static str] = &["Line to condline", "Condline to line"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let (from, convert): (_, fn(&Draft, ShapeId) -> Option<Shape>) = match self.to {
            LineKind::Conditional => (ShapeKind::Line, conditional),
            LineKind::Plain => (ShapeKind::Conditional, plain),
        };
        let mut lines = draft.selected();
        lines.retain(|id| draft.get(*id).is_some_and(|piece| piece.shape.kind() == from));
        if lines.is_empty() {
            let what = if self.to == LineKind::Plain { "conditional lines" } else { "lines" };
            return Err(Refusal::NeedsSelection(what.into()));
        }
        let new: Vec<_> = lines.into_iter().filter_map(|id| Some((id, convert(&draft, id)?))).collect();
        if new.is_empty() {
            return Err(Refusal::Impossible("None of the lines is where exactly two surfaces meet".into()));
        }
        let counts = vec![Count::new(new.len(), "line converted", "lines converted")];
        for (id, shape) in new {
            draft.swap(id, [shape]);
        }
        Ok(Output { edit: draft.finish(), select: Select::Added, counts, ..Output::default() })
    }
}
