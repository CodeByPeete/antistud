use std::collections::HashSet;
use std::sync::Arc;

use ldraw::{Document, Item, LineId, ShapeKind};
use mesh::Placement;
use tools::{Grip, Selection};

/// What only changes its place while something is held, and not its form. Who draws it can keep its picture.
#[derive(Clone, Debug, Default)]
pub struct Carried {
    /// The lines of these shapes and files.
    pub lines: HashSet<LineId>,
    /// The files among them.
    pub files: HashSet<LineId>,
    /// The edges and conditional lines among them that also give light to surfaces that do change.
    pub beside: HashSet<LineId>,
}

impl Carried {
    /// What a grip carries. Light is blended over edges, so that a surface at an edge that is stretched changes too.
    pub fn new(grip: &Grip) -> Self {
        let is_whole = |corners: &[Option<usize>]| corners.iter().all(Option::is_some);
        let is_edge = |kind: ShapeKind| matches!(kind, ShapeKind::Line | ShapeKind::Conditional);
        let stretched = grip.shapes().filter(|(_, shape, corners)| is_edge(shape.kind()) && !is_whole(corners));
        let stretched: HashSet<usize> = stretched.flat_map(|(.., corners)| &corners[..2]).flatten().copied().collect();
        let mut changing = HashSet::new();
        let mut carried = Self::default();
        for (line, shape, corners) in grip.shapes() {
            let is_at = |points: &HashSet<usize>| corners.iter().flatten().any(|point| points.contains(point));
            if is_whole(corners) && !(shape.kind().is_face() && is_at(&stretched)) {
                carried.lines.insert(line);
            } else if shape.kind().is_face() {
                changing.extend(corners.iter().flatten().copied());
            }
        }
        for (line, _, corners) in
            grip.shapes().filter(|(line, shape, _)| is_edge(shape.kind()) && carried.lines.contains(line))
        {
            if corners[..2].iter().flatten().any(|point| changing.contains(point)) {
                carried.beside.insert(line);
            }
        }
        carried.files.extend(grip.references());
        carried.lines.extend(&carried.files);
        carried
    }
}

/// How something is carried at the moment.
#[derive(Clone, Copy)]
pub struct Carry<'a> {
    /// What it is.
    pub what: &'a Arc<Carried>,
    /// The part when it was grabbed.
    pub start: &'a Document,
    /// What was selected then.
    pub selection: &'a Selection,
    /// Where it is now, seen from where it was.
    pub by: Placement,
}

impl Carry<'_> {
    /// Whether this line is carried. A picture that stays where it is moves over a file, so that both can't be drawn as
    /// one.
    pub fn takes(&self, item: &Item) -> bool {
        self.what.lines.contains(&item.line) && (item.texture.is_none() || !self.what.files.contains(&item.line))
    }
}
