use std::collections::BTreeSet;

use decimal::Decimal;
use mesh::{Matrix, Vector, VertexKey};

use crate::check::{Checks, Quad, Subject, corners, is_never_seen};
use crate::facts::is_moved;
use crate::flatten::DEEPEST;
use crate::header;
use crate::issue::{Detail, Issue, IssueKind};
use crate::library::Found;
use crate::meaning::{Fault, Meaning, Reference, Shape, ShapeKind};
use crate::outline::Drawn;
use crate::parse::{FLATTENED, placement};
use crate::{Change, Colour, Document, Edit, Line, LineId};

/// The Edit that repairs some of the issues of a part.
///
/// After each kind of repair the part is checked again, so that several repairs of one line go together and none is
/// made that isn't needed any more.
pub fn fix(subject: &Subject<'_>, issues: &[Issue]) -> Edit {
    let mut checks = Checks::default();
    let mut document = subject.document.clone();
    let mut wanted: BTreeSet<(IssueKind, Option<LineId>, String)> = issues.iter().map(name).collect();
    for kind in IssueKind::ALL.iter().filter(|kind| kind.repair().words().is_some()) {
        while wanted.iter().any(|(wanted, ..)| wanted == kind) {
            let subject = Subject { document: &document, ..*subject };
            let mut found = checks.follow(&subject);
            found.retain(|issue| issue.kind == *kind && wanted.contains(&name(issue)));
            if reaches_further(*kind) {
                found.truncate(1);
            }
            for issue in &found {
                wanted.remove(&name(issue));
            }
            let edit = Edit { changes: found.iter().flat_map(|issue| repair(issue, &subject).changes).collect() };
            let next = document.apply(&edit).map(|applied| applied.document);
            match next {
                Ok(next) if !found.is_empty() => document = next,
                _ => break,
            }
        }
    }
    subject.document.changes_to(&document)
}

/// Tells issues apart, also when the part has changed.
fn name(issue: &Issue) -> (IssueKind, Option<LineId>, String) {
    let field = if let Detail::Field(field) = issue.detail { field.words() } else { "" };
    (issue.kind, issue.line, field.to_owned())
}

/// Whether a repair changes more than the line itself, so that it can't be made together with others of its kind.
const fn reaches_further(kind: IssueKind) -> bool {
    matches!(
        kind,
        IssueKind::Constant
            | IssueKind::InvertsFlat
            | IssueKind::Missing
            | IssueKind::Invalid
            | IssueKind::Misplaced
            | IssueKind::Split
            | IssueKind::HistoryOrder
    )
}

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

fn repair(issue: &Issue, subject: &Subject<'_>) -> Edit {
    let Some(line) = issue.line.and_then(|line| subject.document.line(line)) else {
        return header::repair(issue, subject);
    };
    let id = line.id();
    let words = |change: &dyn Fn(usize, &str) -> Option<String>| Change::Replace(id, with_words(line.text(), change));
    let shape = if let Meaning::Shape(shape) = line.meaning() { Some(&**shape) } else { None };
    let is_number = |at: usize| at > 1 && (at < 14 || shape.is_some());
    let single = match issue.kind {
        IssueKind::NoLineType
        | IssueKind::Circular
        | IssueKind::MissingFile
        | IssueKind::SamePoints
        | IssueKind::CornersInLine
        | IssueKind::InvertsNothing
        | IssueKind::Copy
        | IssueKind::NeverSeen
        | IssueKind::InliningTrace
        | IssueKind::OwnCommand
        | IssueKind::ToDo
        | IssueKind::OwnPoint => Change::Remove(id),
        IssueKind::WordCount => Change::Replace(id, fitted(line.text())),
        IssueKind::Slash => words(&|at, word| (at > 13).then(|| word.replace('/', "\\"))),
        IssueKind::UpperCase => words(&|at, word| (at > 13).then(|| word.to_lowercase())),
        IssueKind::CertifiesClipping => {
            let rest = line.text().split_ascii_whitespace().filter(|word| *word != "CERTIFY");
            Change::Replace(id, rest.collect::<Vec<_>>().join(" "))
        }
        IssueKind::MixedColour => words(&|at, word| {
            let [red, green, blue, _] = subject.palette.surface(Colour::parse(word)?)?;
            (at == 1).then(|| Colour::Direct([red, green, blue]).to_string())
        }),
        IssueKind::EdgeColour => words(&|at, _| (at == 1).then(|| Colour::EDGE.to_string())),
        IssueKind::FaceColour => words(&|at, _| (at == 1).then(|| Colour::MAIN.to_string())),
        IssueKind::Exponent => words(&|at, word| {
            let number = word.parse::<Decimal>().ok().filter(|_| is_number(at) && word.contains(['e', 'E']))?;
            Some(number.to_string())
        }),
        IssueKind::CommentStroke => words(&|at, _| (at == 1).then(|| "//".to_owned())),
        IssueKind::Flattened => return restored(line).map(|text| Change::Replace(id, text)).into_iter().collect(),
        IssueKind::StretchedFlat => return unstretched(line, &issue.detail).into_iter().collect(),
        IssueKind::Moved => return followed(line, subject).into_iter().collect(),
        IssueKind::InvertsFlat => return mirrored(line, subject.document, &issue.detail),
        IssueKind::Constant => return written_out(line, subject.document),
        IssueKind::SameControls
        | IssueKind::SameCorners
        | IssueKind::Crossed
        | IssueKind::Concave
        | IssueKind::Bent
        | IssueKind::SlightlyBent
        | IssueKind::FlatCorner => {
            let Some(shape) = shape else { return Edit::default() };
            let shapes = reshaped(shape, issue, subject);
            return in_place_of(id, shapes.iter().map(ToString::to_string).collect());
        }
        _ => return header::repair(issue, subject),
    };
    std::iter::once(single).collect()
}

/// Lets other lines stand where one was.
pub(crate) fn in_place_of(line: LineId, mut texts: Vec<String>) -> Edit {
    if texts.is_empty() {
        return std::iter::once(Change::Remove(line)).collect();
    }
    let rest = texts.split_off(1);
    let first = texts.into_iter().map(|text| Change::Replace(line, text));
    first.chain((!rest.is_empty()).then_some(Change::Insert(crate::Place::After(line), rest))).collect()
}

/// The line with as many words as it needs.
fn fitted(line: &str) -> String {
    let mut words: Vec<&str> = line.split_ascii_whitespace().collect();
    let (count, colour) = match words[0] {
        "1" => (15, "16"),
        "2" => (8, "24"),
        "3" => (11, "16"),
        "4" => (14, "16"),
        _ => (14, "24"),
    };
    while words.len() < count {
        words.push(match words.len() {
            1 => colour,
            5 | 9 | 13 if count == 15 => "1",
            14 => "subfile.dat",
            _ => "0",
        });
    }
    words.truncate(count);
    words.join(" ")
}

/// A flattened reference with 1 for every zero on the diagonal that stands alone in its row or its column.
fn restored(line: &Line) -> Option<String> {
    let words: Vec<&str> = line.text().split_ascii_whitespace().collect();
    let Meaning::Faulty(Fault::Flattened) = line.meaning() else { return None };
    let matrix = placement(words.get(2..14)?, |word| word.parse().ok())?.matrix;
    let is_empty = |vector: Vector<Decimal>| vector.0.iter().all(|value| value.is_zero());
    let columns = matrix.columns();
    let is_lost = |axis: usize| is_empty(matrix[axis]) || matrix[axis][axis].is_zero() && is_empty(columns[axis]);
    let text = with_words(line.text(), |at, _| {
        let axis = [5, 9, 13].iter().position(|diagonal| *diagonal == at)?;
        is_lost(axis).then(|| "1".to_owned())
    });
    (text != line.text()).then_some(text)
}

/// Replaces one column of the matrix of a reference.
fn with_column(reference: &Reference, axis: usize, column: Vector<Decimal>) -> Reference {
    let mut columns = reference.placement.matrix.columns();
    columns[axis] = column;
    let mut reference = reference.clone();
    reference.placement.matrix = Matrix::from_columns(columns);
    reference
}

/// A reference to a flat file, with length 1 along the axis where the file has no size.
fn unstretched(line: &Line, detail: &Detail) -> Option<Change> {
    let (Meaning::Reference(reference), Detail::Axis(axis)) = (line.meaning(), detail) else { return None };
    let rows = [[0, 2, 1], [1, 0, 2], [2, 1, 0]][*axis];
    let old = reference.placement.matrix.columns()[*axis];
    let tried = rows.iter().map(|row| {
        let mut column = Vector::ZERO;
        column[*row] = if old[*row].is_negative() { -Decimal::ONE } else { Decimal::ONE };
        with_column(reference, *axis, column)
    });
    let is_good = |tried: &Reference| tried.placement.matrix.map(Decimal::to_f32).determinant().abs() >= FLATTENED;
    tried.into_iter().find(is_good).map(|reference| Change::Replace(line.id(), reference.to_string()))
}

/// A reference to the file that a moved one names, through as many steps as it takes.
fn followed(line: &Line, subject: &Subject<'_>) -> Option<Change> {
    let Meaning::Reference(reference) = line.meaning() else { return None };
    let mut reference = (**reference).clone();
    for _ in 0..DEEPEST {
        let Found::Here(_, definition) = subject.library.find(&reference.name) else { return None };
        if !is_moved(&definition) {
            let text = reference.to_string();
            return (text != line.text()).then_some(Change::Replace(line.id(), text));
        }
        let next = definition.document().lines().find_map(|line| match Drawn::of(line.meaning()) {
            Some(Drawn::Reference(next)) => Some(next.clone()),
            _ => None,
        })?;
        reference.placement = reference.placement * next.placement;
        reference.name = next.name;
        if next.colour != Colour::MAIN {
            reference.colour = next.colour;
        }
    }
    None
}

/// Takes away an `INVERTNEXT` and mirrors the flat file behind it instead.
fn mirrored(line: &Line, document: &Document, detail: &Detail) -> Edit {
    let position = document.position(line.id()).unwrap_or_default();
    let next = document.lines().skip(position + 1).find(|line| *line.meaning() != Meaning::Blank);
    let (Some(next), Detail::Axis(axis)) = (next, detail) else { return Edit::default() };
    let Meaning::Reference(reference) = next.meaning() else { return Edit::default() };
    let mirrored = with_column(reference, *axis, -reference.placement.matrix.columns()[*axis]);
    [Change::Remove(line.id()), Change::Replace(next.id(), mirrored.to_string())].into_iter().collect()
}

/// Writes the value of a constant wherever its name is used, up to where the name gets another value.
fn written_out(line: &Line, document: &Document) -> Edit {
    let Meaning::Constant(constant) = line.meaning() else { return Edit::default() };
    let (name, value) = (&*constant.name, &*constant.value);
    let negative = value.strip_prefix('-').map_or_else(|| format!("-{value}"), str::to_owned);
    let mut changes = vec![Change::Remove(line.id())];
    let position = document.position(line.id()).unwrap_or_default();
    for line in document.lines().skip(position + 1) {
        let text = match line.meaning() {
            Meaning::Constant(_) => {
                with_words(line.text(), |at, word| (at == 5).then(|| in_formula(word, name, value)))
            }
            Meaning::Shape(_) | Meaning::Reference(_) | Meaning::Solid(_) => {
                // The names of solids come first and mean something else.
                let first = match &line.text().split_ascii_whitespace().nth(2) {
                    Some(word) if word.starts_with("CSG_TRANSFORM") => 5,
                    Some(word) if word.starts_with("CSG_") => 4,
                    _ => 1,
                };
                let last = if matches!(line.meaning(), Meaning::Reference(_)) { 13 } else { usize::MAX };
                with_words(line.text(), |at, word| {
                    if !(first..=last).contains(&at) {
                        None
                    } else if word == name {
                        Some(value.to_owned())
                    } else {
                        (word.strip_prefix('-') == Some(name)).then(|| negative.clone())
                    }
                })
            }
            _ => continue,
        };
        if text != line.text() {
            changes.push(Change::Replace(line.id(), text));
        }
        if matches!(line.meaning(), Meaning::Constant(other) if other.name == name) {
            break;
        }
    }
    Edit { changes }
}

/// Replaces a name in a formula, but not where it is a piece of a longer one.
fn in_formula(formula: &str, name: &str, value: &str) -> String {
    let is_part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.');
    let mut text = String::new();
    let mut rest = formula;
    while let Some(at) = rest.find(name) {
        let (before, after) = (&rest[..at], &rest[at + name.len()..]);
        let is_whole =
            !is_part(before.chars().next_back().or(text.chars().next_back())) && !is_part(after.chars().next());
        text.push_str(before);
        text.push_str(&if is_whole { format!("({value})") } else { name.to_owned() });
        rest = after;
    }
    text + rest
}

/// What stands for a broken shape.
fn reshaped(shape: &Shape, issue: &Issue, subject: &Subject<'_>) -> Vec<Shape> {
    let [a, b, c, d] = corners(shape);
    let colour = shape.colour;
    // Two triangles along the line that starts at this corner, with an edge between them if it can ever be seen.
    let split = |corner: usize| {
        let [a, b, c, d] = if corner.is_multiple_of(2) { [a, b, c, d] } else { [b, c, d, a] };
        let edge = Shape::conditional(Colour::EDGE, [c, a], [b, d]);
        let faces = [[a, b, c], [c, d, a]].map(|corners| Shape::triangle(colour, corners));
        let is_seen = !is_never_seen(&edge.points().iter().map(|point| point.real()).collect::<Vec<_>>());
        faces.into_iter().chain(is_seen.then_some(edge)).collect()
    };
    let points = [a, b, c, d].map(Vector::real);
    let quad = Quad::new(&points);
    match issue.kind {
        IssueKind::SameControls => vec![Shape::line(colour, [a, b])],
        IssueKind::Crossed => {
            let mut points = [a, b, c, d];
            let first = if let Detail::Swap(first) = issue.detail { first } else { 0 };
            points.swap(first, first + 1);
            vec![Shape::quad(colour, points)]
        }
        IssueKind::Concave => split(quad.inward_corner().unwrap_or_default()),
        IssueKind::Bent | IssueKind::SlightlyBent => {
            let bend = quad.bend();
            split(usize::from(bend.min(180.0 - bend) <= subject.limits.error))
        }
        IssueKind::FlatCorner => match quad.straight_corners()[..] {
            [corner] => {
                let all = [a, b, c, d];
                if is_shared(all[corner], subject.document) {
                    split(corner)
                } else {
                    vec![Shape::triangle(colour, std::array::from_fn(|step| all[(corner + 1 + step) % 4]))]
                }
            }
            _ => Vec::new(),
        },
        _ => {
            let mut left = vec![a, b, c, d];
            let mut keys = left.iter().map(|point| VertexKey::new(*point)).collect::<Vec<_>>();
            for at in (0..4).rev() {
                if keys.len() > 1 && keys[at] == keys[(at + 1) % keys.len()] {
                    left.remove(at);
                    keys.remove(at);
                }
            }
            match left[..] {
                [a, b, c] => vec![Shape::triangle(colour, [a, b, c])],
                _ => Vec::new(),
            }
        }
    }
}

/// Whether more than one surface has this corner.
fn is_shared(corner: crate::Point, document: &Document) -> bool {
    let key = VertexKey::new(corner);
    let has_it = |line: &&std::sync::Arc<Line>| match line.meaning() {
        Meaning::Shape(shape) if matches!(shape.kind(), ShapeKind::Triangle | ShapeKind::Quad) => {
            shape.points().iter().any(|point| VertexKey::new(*point) == key)
        }
        _ => false,
    };
    document.lines().filter(has_it).nth(1).is_some()
}
