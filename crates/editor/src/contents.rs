use std::collections::BTreeMap;

use ldraw::{Document, Drawn, LineId, Meaning, ShapeKind};

/// What a part is made of, found in one pass through its lines. [`Part::contents`](crate::Part::contents) keeps it, so
/// that everything that shows some of it goes through the lines of a large part only once after each change.
#[derive(Debug, Default)]
pub struct Contents {
    /// The lines that draw something by what they are, those with the most work in them first.
    pub kinds: Vec<(&'static str, Vec<LineId>)>,
    /// How often other files are used, by the names in the lines.
    pub files: BTreeMap<String, usize>,
}

impl Contents {
    pub(crate) fn of(document: &Document) -> Self {
        use ShapeKind::{Conditional, Distance, Line, Protractor, Quad, Triangle, Vertex};
        const SUBPARTS: usize = 4;
        let kinds = [Quad, Triangle, Line, Conditional].map(shape_name).into_iter();
        let kinds = kinds.chain([SUBPART, SOLID]).chain([Vertex, Distance, Protractor].map(shape_name));
        let mut kinds: Vec<_> = kinds.map(|name| (name, Vec::new())).collect();
        let mut files: BTreeMap<String, usize> = BTreeMap::new();
        for line in document.lines() {
            let at = match Drawn::of(line.meaning()) {
                None => continue,
                Some(Drawn::Reference(reference)) => {
                    match files.get_mut(&*reference.name) {
                        Some(count) => *count += 1,
                        None => drop(files.insert(reference.name.clone(), 1)),
                    }
                    SUBPARTS
                }
                Some(Drawn::Solid { .. }) => SUBPARTS + 1,
                Some(Drawn::Shape(shape)) => match shape.kind() {
                    Quad => 0,
                    Triangle => 1,
                    Line => 2,
                    Conditional => 3,
                    Vertex => 6,
                    Distance => 7,
                    Protractor => 8,
                },
            };
            kinds[at].1.push(line.id());
        }
        kinds.retain(|(_, lines)| !lines.is_empty());
        Self { kinds, files }
    }

    /// The lines of a kind.
    pub(crate) fn of_kind(&self, kind: ShapeKind) -> &[LineId] {
        let found = self.kinds.iter().find(|(name, _)| *name == shape_name(kind));
        found.map_or(&[], |(_, lines)| lines)
    }
}

const SUBPART: &str = "Subpart";
const SOLID: &str = "Solid";

const fn shape_name(kind: ShapeKind) -> &'static str {
    match kind {
        ShapeKind::Line => "Line",
        ShapeKind::Triangle => "Triangle",
        ShapeKind::Quad => "Quad",
        ShapeKind::Conditional => "Conditional line",
        ShapeKind::Vertex => "Point",
        ShapeKind::Distance => "Distance",
        ShapeKind::Protractor => "Angle",
    }
}

/// What a line of a part is called.
pub fn kind_name(meaning: &Meaning) -> &'static str {
    match (Drawn::of(meaning), meaning) {
        (Some(Drawn::Shape(shape)), _) => shape_name(shape.kind()),
        (Some(Drawn::Reference(_)), _) => SUBPART,
        (Some(Drawn::Solid { .. }), _) => SOLID,
        (None, Meaning::Backdrop(_)) => "Picture",
        _ => "Text",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_counted_by_what_they_draw_also_behind_pictures() {
        let text = "0 Name\n2 24 0 0 0 1 0 0\n0 !: 4 16 0 0 0 1 0 0 1 1 0 0 1 0\n4 16 0 0 0 1 0 0 1 1 0 0 1 0\n\
                    1 16 0 0 0 1 0 0 0 1 0 0 0 1 b.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 a.dat\n1 7 0 0 0 1 0 0 0 1 0 0 0 1 b.dat";
        let contents = Contents::of(&Document::parse(text));
        let kinds: Vec<_> = contents.kinds.iter().map(|(name, lines)| (*name, lines.len())).collect();
        assert_eq!(kinds, [("Quad", 2), ("Line", 1), ("Subpart", 3)]);
        assert_eq!(contents.files.into_iter().collect::<Vec<_>>(), [("a.dat".to_owned(), 1), ("b.dat".to_owned(), 2)]);
    }
}
