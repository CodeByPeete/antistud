use ldraw::{Shape, ShapeKind};

use crate::draft::{Draft, Extent, Piece, ShapeId};
use crate::settings::{choice, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal, Select};

choice! {
    /// What lines become.
    pub enum LineKind {
        Conditional = "conditional", "Conditional lines";
        Plain = "plain", "Lines";
    }
}

settings! {
    /// Makes conditional lines of the selected lines, or the other way round.
    pub struct ConvertLines {
        to: LineKind = LineKind::Conditional, "Turn into", LineKind::KIND,
            "A line becomes a conditional one if exactly two surfaces meet there.";
    }
}

/// The conditional line in the place of a line: from both surfaces there it gets the first other point as a control.
fn conditional(draft: &Draft, line: &Piece) -> Option<Shape> {
    let (&[a, b], &[from, to]) = (line.corners(), line.shape.points()) else { return None };
    let [one, other] = draft.faces_between([a, b]).try_into().ok()?;
    let control = |face: ShapeId| {
        let others = draft.get(face)?.corners().iter().copied().filter(|corner| ![a, b].contains(corner));
        draft.sorted(others).first().map(|corner| draft.point(*corner))
    };
    Some(Shape::conditional(line.shape.colour, [from, to], [control(one)?, control(other)?]))
}

/// The line in the place of a conditional one.
fn plain(_: &Draft, line: &Piece) -> Option<Shape> {
    Shape::new(ShapeKind::Line, line.shape.colour, line.shape.points().get(..2)?)
}

impl Operation for ConvertLines {
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let (from, convert): (_, fn(&Draft, &Piece) -> Option<Shape>) = match self.to {
            LineKind::Conditional => (ShapeKind::Line, conditional),
            LineKind::Plain => (ShapeKind::Conditional, plain),
        };
        let lines = Extent::Selection.shapes(&draft, |piece| piece.shape.kind() == from);
        if lines.is_empty() {
            let what = if self.to == LineKind::Plain { "conditional lines" } else { "lines" };
            return Err(Refusal::NeedsSelection(what.into()));
        }
        let new: Vec<_> = lines.into_iter().filter_map(|id| Some((id, convert(&draft, draft.get(id)?)?))).collect();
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
