use std::collections::BTreeSet;
use std::sync::Arc;

use decimal::Decimal;
use mesh::Placement;

use crate::library::{FileKey, Found, Library};
use crate::meaning::{Reference, Shape, ShapeKind};
use crate::outline::{Audience, Drawn, Outline};
use crate::{Colour, Document, LineId};

/// References inside references are followed this deep.
pub const DEEPEST: usize = 16;

/// A shape of a part or of one of its files, put where it is seen.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// The line of the part that draws it: its own line, or the reference it comes with.
    pub line: LineId,
    /// Whether it comes with a reference.
    pub inside: bool,
    /// The shape in the coordinates of the part. The main colour is replaced by the one of the reference.
    pub shape: Shape,
    /// Whether corners go clockwise around the front. Nothing if that is not known.
    pub clockwise: Option<bool>,
    /// Whether the back may be left out.
    pub clipped: bool,
}

/// A part with the content of all its files.
#[derive(Clone, Debug, Default)]
pub struct Flattened {
    /// All shapes, in the order of the lines.
    pub shapes: Vec<Placed>,
    /// Files whose content has to be loaded first. What they draw is missing.
    pub not_loaded: BTreeSet<FileKey>,
}

/// Puts everything a part draws into one list, as seen by programs that don't show pictures on surfaces.
///
/// `file` is where the part itself is in the library, so that it can't draw itself.
pub fn flatten(document: &Document, file: Option<&FileKey>, library: &Library) -> Flattened {
    let mut result = Flattened::default();
    let context = Context { placement: Placement::IDENTITY, colour: Colour::MAIN, inverted: false, clipped: true };
    let mut path = file.iter().map(|file| file.path.clone()).collect();
    walk(document, &Outline::new(document), library, &context, None, &mut path, &mut result);
    result
}

/// What the references above a file say about it.
struct Context {
    placement: Placement<Decimal>,
    colour: Colour,
    inverted: bool,
    clipped: bool,
}

impl Context {
    fn below(&self, reference: &Reference, inverted: bool, clipped: bool) -> Self {
        Self {
            placement: self.placement * reference.placement,
            colour: self.colour_of(reference.colour),
            inverted: self.inverted ^ inverted ^ reference.placement.matrix.determinant().is_negative(),
            clipped: self.clipped && clipped,
        }
    }

    fn colour_of(&self, colour: Colour) -> Colour {
        if colour == Colour::MAIN { self.colour } else { colour }
    }
}

fn walk(
    document: &Document,
    outline: &Outline,
    library: &Library,
    context: &Context,
    source: Option<LineId>,
    path: &mut Vec<Arc<str>>,
    result: &mut Flattened,
) {
    for item in &outline.items {
        if item.audience == Audience::WithTextures {
            continue;
        }
        let line = source.unwrap_or(item.line);
        match document.line_at(item.position).and_then(|line| Drawn::of(line.meaning())) {
            Some(Drawn::Shape(shape)) => {
                // Measuring lines only show in the file they are in.
                if source.is_some() && matches!(shape.kind(), ShapeKind::Distance | ShapeKind::Protractor) {
                    continue;
                }
                let mut placed = shape.clone();
                if source.is_some() {
                    placed = placed.map(|point| context.placement * point);
                    placed.colour = context.colour_of(placed.colour);
                }
                result.shapes.push(Placed {
                    line,
                    inside: source.is_some(),
                    shape: placed,
                    clockwise: item.clockwise.map(|clockwise| clockwise ^ context.inverted),
                    clipped: item.clipped && context.clipped,
                });
            }
            Some(Drawn::Reference(reference)) if path.len() < DEEPEST => match library.find(&reference.name) {
                Found::Here(file, definition) if !path.contains(&file.path) => {
                    let below = context.below(reference, item.inverted, item.clipped);
                    path.push(file.path);
                    walk(definition.document(), definition.outline(), library, &below, Some(line), path, result);
                    path.pop();
                }
                Found::NotLoaded(file) => {
                    result.not_loaded.insert(file);
                }
                _ => {}
            },
            _ => {}
        }
    }
}
