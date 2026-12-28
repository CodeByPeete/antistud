use std::collections::BTreeMap;

use decimal::Decimal;
use ldraw::{Document, Found, Library, LineId, Meaning, flatten};

/// The line that turns a reference inside out, if there is one.
pub(crate) fn inverting_line(document: &Document, reference: LineId) -> Option<LineId> {
    let position = document.position(reference)?;
    let before = (0..position).rev().filter_map(|at| document.line_at(at));
    for line in before {
        match line.meaning() {
            Meaning::InvertNext => return Some(line.id()),
            Meaning::Reference(_) => return None,
            _ => {}
        }
    }
    None
}

/// Knows which files are flat. It looks at each file once.
pub(crate) struct Flatness<'a> {
    library: &'a Library,
    known: BTreeMap<String, Option<usize>>,
}

impl<'a> Flatness<'a> {
    pub fn new(library: &'a Library) -> Self {
        Self { library, known: BTreeMap::new() }
    }

    /// The one axis along which everything in a file is at 0, if there is one.
    pub fn axis(&mut self, name: &str) -> Option<usize> {
        if let Some(known) = self.known.get(name) {
            return *known;
        }
        let axis = self.look(name);
        self.known.insert(name.to_owned(), axis);
        axis
    }

    fn look(&self, name: &str) -> Option<usize> {
        let Found::Here(file, definition) = self.library.find(name) else { return None };
        let shapes = flatten(definition.document(), Some(&file), self.library).shapes;
        let is_flat = |axis: &usize| {
            let mut points = shapes.iter().flat_map(|placed| placed.shape.points());
            points.all(|point| point[*axis].abs() < Decimal::new(1, 3))
        };
        let mut flat = (0..3).filter(is_flat);
        flat.next().filter(|_| flat.next().is_none())
    }
}
