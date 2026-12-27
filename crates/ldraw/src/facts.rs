use std::collections::HashMap;
use std::sync::Arc;

use mesh::{Placement, Vector};

use crate::flatten::DEEPEST;
use crate::library::{Definition, FileKey, Found, Library};
use crate::outline::{Audience, Drawn, Outline};

/// Points closer to a plane than this lie in it.
const FLAT: f64 = 0.001;

/// What matters to the lines that refer to a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Facts {
    /// Along which axes it has no size. All three mean that it draws nothing.
    pub flat: [bool; 3],
    /// Whether it, or a file in it, only says where its content is now.
    pub moved: bool,
    /// Whether it is part of itself or of the part that is checked.
    pub circular: bool,
}

/// What is known about files, so that each is looked at once.
#[derive(Clone, Debug, Default)]
pub(crate) struct KnownFiles(HashMap<FileKey, Facts>);

impl KnownFiles {
    /// Looks at a file. `path` has the files that are open already, from the part inwards.
    pub fn facts(
        &mut self,
        file: &FileKey,
        definition: &Definition,
        library: &Library,
        path: &mut Vec<FileKey>,
    ) -> Facts {
        if let Some(facts) = self.0.get(file) {
            return *facts;
        }
        let mut facts = Facts { flat: [true; 3], moved: is_moved(definition), circular: false };
        path.push(file.clone());
        for name in names(definition.outline(), definition) {
            let Found::Here(inner, definition) = library.find(name) else { continue };
            if path.contains(&inner) || path.len() > DEEPEST {
                facts.circular |= path.contains(&inner);
                continue;
            }
            let inner = self.facts(&inner, &definition, library, path);
            facts.moved |= inner.moved;
            facts.circular |= inner.circular;
        }
        path.pop();
        if !facts.circular {
            measure(definition, &Placement::IDENTITY, library, &mut facts.flat);
        }
        self.0.insert(file.clone(), facts);
        facts
    }
}

/// Whether the first line only says where the content is now.
pub(crate) fn is_moved(definition: &Definition) -> bool {
    definition.document().line_at(0).is_some_and(|line| line.text().trim_start().starts_with("0 ~Moved to"))
}

/// The files that a file refers to, each once.
fn names<'a>(outline: &Outline, definition: &'a Definition) -> Vec<&'a str> {
    let line = |position| definition.document().line_at(position);
    let mut names: Vec<&str> = outline.items.iter().filter_map(|item| name(line(item.position)?)).collect();
    names.sort_unstable();
    names.dedup();
    names
}

fn name(line: &Arc<crate::Line>) -> Option<&str> {
    match Drawn::of(line.meaning())? {
        Drawn::Reference(reference) => Some(&reference.name),
        Drawn::Shape(_) => None,
    }
}

/// Finds out along which axes everything stays flat, and stops as soon as nothing can be.
fn measure(definition: &Definition, placement: &Placement, library: &Library, flat: &mut [bool; 3]) {
    for item in &definition.outline().items {
        if *flat == [false; 3] {
            return;
        }
        if item.audience == Audience::WithTextures {
            continue;
        }
        let drawn = definition.document().line_at(item.position).and_then(|line| Drawn::of(line.meaning()));
        match drawn {
            Some(Drawn::Shape(shape)) => {
                for point in shape.points() {
                    let Vector(point) = *placement * point.real();
                    flat.iter_mut().zip(point).for_each(|(flat, value)| *flat &= value.abs() <= FLAT);
                }
            }
            Some(Drawn::Reference(reference)) => {
                if let Found::Here(_, inner) = library.find(&reference.name) {
                    measure(&inner, &(*placement * reference.placement.to()), library, flat);
                }
            }
            None => {}
        }
    }
}
