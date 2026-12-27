use std::collections::HashMap;

use decimal::{Decimal, evaluate};

use crate::meaning::{Fault, Meaning, Point, ShapeKind};
use crate::{Document, Line, LineId};

/// Changes words of a line and keeps the spaces between them. Words count from 0.
pub(crate) fn with_words(line: &str, change: impl Fn(usize, &str) -> Option<String>) -> String {
    let mut text = String::with_capacity(line.len());
    let mut rest = line;
    let mut at = 0;
    while let Some(start) = rest.find(|c: char| !c.is_ascii_whitespace()) {
        let end = rest[start..].find(|c: char| c.is_ascii_whitespace()).map_or(rest.len(), |end| start + end);
        text.push_str(&rest[..start]);
        text.push_str(&change(at, &rest[start..end]).unwrap_or_else(|| rest[start..end].to_owned()));
        rest = &rest[end..];
        at += 1;
    }
    text + rest
}

/// The word with which the points of a shape begin.
const fn first_number(kind: ShapeKind) -> usize {
    match kind {
        ShapeKind::Line | ShapeKind::Triangle | ShapeKind::Quad | ShapeKind::Conditional => 2,
        ShapeKind::Vertex => 3,
        ShapeKind::Distance | ShapeKind::Protractor => 4,
    }
}

impl Line {
    /// Which point of its shape is written at a byte of the line.
    pub fn point_at(&self, column: usize) -> Option<usize> {
        let Meaning::Shape(shape) = self.meaning() else { return None };
        let before = self.text().get(..column)?;
        let is_inside = !before.ends_with(|c: char| c.is_ascii_whitespace())
            || self.text()[column..].starts_with(|c: char| !c.is_ascii_whitespace());
        let is_between_words = before.ends_with(|c: char| c.is_ascii_whitespace());
        let word = before.split_ascii_whitespace().count().checked_sub(usize::from(!is_between_words))?;
        let point = word.checked_sub(first_number(shape.kind()))? / 3;
        (is_inside && point < shape.points().len()).then_some(point)
    }

    /// The line with another place for one point of its shape. The rest stays as it is written.
    pub fn with_point(&self, point: usize, place: Point) -> String {
        let Meaning::Shape(shape) = self.meaning() else { return self.text().to_owned() };
        let first = first_number(shape.kind()) + 3 * point;
        with_words(self.text(), |at, _| Some(place.0.get(at.checked_sub(first)?)?.to_string()))
    }
}

/// A line that can't be read with the results of its formulas instead of them, for example `1/2.0` or `sin(rad(30))`.
/// Nothing if there is nothing to work out.
pub fn calculated(document: &Document, line: LineId) -> Option<String> {
    let line = document.line(line)?;
    let words: Vec<&str> = line.text().split_ascii_whitespace().collect();
    let first = match (line.meaning(), &words[..]) {
        (Meaning::Faulty(Fault::Number), _) => 2,
        (Meaning::Faulty(_) | Meaning::Comment, ["0", "!LPE", "VERTEX", ..]) => 3,
        (Meaning::Faulty(_) | Meaning::Comment, ["0", "!LPE", "DISTANCE" | "PROTRACTOR", ..]) => 4,
        (Meaning::Comment, ["0", "!LPE", command, ..]) if command.starts_with("CSG_TRANSFORM") => 6,
        (Meaning::Comment, ["0", "!LPE", command, ..]) if command.starts_with("CSG_") => 5,
        _ => return None,
    };
    let mut constants: HashMap<&str, Decimal> = HashMap::new();
    for line in document.lines().take(document.position(line.id())?) {
        if let Meaning::Constant(constant) = line.meaning()
            && let Ok(value) = constant.value.parse()
        {
            constants.insert(&constant.name, value);
        }
    }
    let last = if words[0] == "1" { 13 } else { usize::MAX };
    let text = with_words(line.text(), |at, word| {
        if !(first..=last).contains(&at) || word.parse::<Decimal>().is_ok() {
            return None;
        }
        evaluate(word, &|name| constants.get(name).copied()).ok().map(|value| value.to_string())
    });
    (text != line.text()).then_some(text)
}
