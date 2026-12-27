use std::collections::HashMap;

use ldraw::{Change, LineId, Meaning, Outline, Place, Shape, ShapeKind};

use crate::draft::Extent;
use crate::rectangles::turns;
use crate::settings::{Kind, settings};
use crate::sound::is_line;
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};

/// Primitives that are only a rectangle with some edge lines.
const RECTANGLES: [&str; 5] = ["rect.dat", "rect1.dat", "rect2a.dat", "rect2p.dat", "rect3.dat"];

settings! {
    /// Splits every quad into two triangles.
    pub struct SplitTriangles {
        /// Whether quads are split.
        quads: bool = true, "Split quads", Kind::Switch, "";
        /// Whether rect primitives become lines and surfaces of the part first.
        primitives: bool = false, "Take rect primitives apart", Kind::Switch,
            "rect.dat and its variants are replaced by the quad and the lines in them.";
        /// What is split.
        scope: Extent = Extent::Selection, "Work on", Extent::KIND, "";
    }
}

/// The two triangles of a quad. If it is crossed they share the side where it isn't. A quad that is only a line has none.
pub(crate) fn split_quad(quad: &Shape) -> Option<[Shape; 2]> {
    let corners @ [a, b, c, d] = <[_; 4]>::try_from(quad.points()).ok().filter(|_| quad.kind() == ShapeKind::Quad)?;
    if is_line(&corners) {
        return None;
    }
    let against = turns(corners);
    let triangles = match against.iter().filter(|is_against| **is_against).count() {
        2 if against[1] => [[b, a, c], [c, d, b]],
        2 => [[a, b, d], [d, c, a]],
        _ => [[a, b, c], [c, d, a]],
    };
    Some(triangles.map(|corners| Shape::triangle(quad.colour, corners)))
}

impl Operation for SplitTriangles {
    const ID: &'static str = "split-triangles";
    const TITLE: &'static str = "Split into triangles";
    const SECTION: Section = Section::Faces;
    const FORMERLY: &'static [&'static str] = &["Unrectifier", "Split quads"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let is_wanted = |line: LineId| self.scope == Extent::Part || input.selection.lines.contains(&line);
        let is_rectangle = |name: &str| RECTANGLES.iter().any(|other| name.trim().eq_ignore_ascii_case(other));
        let outline = Outline::new(input.document);
        let facing: HashMap<_, _> = outline.items.iter().map(|item| (item.line, item.clockwise)).collect();
        let mut inside: HashMap<LineId, Vec<Shape>> = HashMap::new();
        if self.primitives {
            for placed in input.flattened().shapes.into_iter().filter(|placed| placed.inside.is_some()) {
                // The part may count its corners the other way round than the primitive.
                let turns = placed.clockwise.zip(facing[&placed.line]).is_some_and(|(there, here)| there != here);
                let shape = if turns { placed.shape.flipped() } else { placed.shape };
                inside.entry(placed.line).or_default().push(shape);
            }
        }
        let split = |shape: &Shape| split_quad(shape).filter(|_| self.quads);
        let (mut quads, mut primitives, mut changes) = (0, 0, Vec::new());
        for line in input.document.lines().filter(|line| is_wanted(line.id())) {
            let mut shapes = match line.meaning() {
                Meaning::Shape(shape) if self.quads && shape.kind() == ShapeKind::Quad => vec![(**shape).clone()],
                Meaning::Reference(reference) if is_rectangle(&reference.name) => {
                    let Some(shapes) = inside.remove(&line.id()) else { continue };
                    primitives += 1;
                    shapes
                }
                _ => continue,
            };
            let before = quads;
            let texts = shapes.drain(..).flat_map(|shape| match split(&shape) {
                Some(triangles) => {
                    quads += 1;
                    triangles.map(|triangle| triangle.to_string()).to_vec()
                }
                None => vec![shape.to_string()],
            });
            let texts: Vec<_> = texts.collect();
            if quads > before || matches!(line.meaning(), Meaning::Reference(_)) {
                changes.extend([Change::Remove(line.id()), Change::Insert(Place::After(line.id()), texts)]);
            }
        }
        if changes.is_empty() && self.scope == Extent::Selection {
            return Err(Refusal::NeedsSelection(if self.quads { "quads" } else { "rect primitives" }.into()));
        }
        let counts = vec![
            Count::new(quads, "quad split", "quads split"),
            Count::new(primitives, "rect primitive taken apart", "rect primitives taken apart"),
        ];
        Ok(Output { edit: changes.into_iter().collect(), select: Select::Added, counts, ..Output::default() })
    }
}
