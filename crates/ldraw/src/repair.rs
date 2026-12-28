use std::collections::BTreeSet;
use std::ops::RangeInclusive;

use decimal::Decimal;
use mesh::{Matrix, Vector, VertexKey};

use crate::check::{Checks, Quad, Subject, is_never_seen, is_same_point};
use crate::facts::is_moved;
use crate::flatten::DEEPEST;
use crate::header;
use crate::issue::{Detail, Issue, IssueKind};
use crate::library::Found;
use crate::meaning::{Facing, Fault, Meaning, Reference, Shape, ShapeKind, lost_axes};
use crate::outline::Drawn;
use crate::parse::{FLATTENED, placement};
use crate::words::{numbers, with_words, without_exponents};
use crate::{Change, Colour, Document, Edit, HeaderField, Line, LineId, Place, Point};

/// The words of a line with the colour and with the name of a file.
const COLOUR: RangeInclusive<usize> = 1..=1;
const NAME: RangeInclusive<usize> = 14..=usize::MAX;

/// The Edit that repairs some of the issues of a part.
///
/// After each kind of repair the part is checked again, so that several repairs of one line go together and none is
/// made that isn't needed any more.
pub fn fix(subject: &Subject<'_>, issues: &[Issue]) -> Edit {
    let mut checks = Checks::default();
    let mut document = subject.document.clone();
    let mut wanted: BTreeSet<(IssueKind, Option<LineId>, usize)> = issues.iter().map(name).collect();
    for kind in IssueKind::ALL.iter().filter(|kind| kind.repair().words().is_some()) {
        while wanted.iter().any(|(wanted, ..)| wanted == kind) {
            let subject = Subject { document: &document, ..*subject };
            let mut found = checks.follow(&subject).to_vec();
            found.retain(|issue| issue.kind == *kind && wanted.contains(&name(issue)));
            // Repairs that go together may not change the same line.
            if reaches_further(*kind) {
                found.truncate(1);
            }
            found.dedup_by_key(|issue| issue.line);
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
fn name(issue: &Issue) -> (IssueKind, Option<LineId>, usize) {
    let detail = match issue.detail {
        Detail::Field(field) => field as usize,
        Detail::Axis(axis) => axis,
        _ => 0,
    };
    (issue.kind, issue.line, detail)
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

fn repair(issue: &Issue, subject: &Subject<'_>) -> Edit {
    let document = subject.document;
    let Some(line) = issue.line.and_then(|line| document.line(line)) else { return header::repair(issue, subject) };
    let id = line.id();
    let with = |place: RangeInclusive<usize>, new: &dyn Fn(&str) -> String| {
        Some(with_words(line.text(), |at, word| place.contains(&at).then(|| new(word))))
    };
    let text = match issue.kind {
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
        | IssueKind::OwnPoint
        | IssueKind::Double => {
            // What was only for it would change the next line.
            let position = document.position(id).unwrap_or_default();
            let first = if line.meaning().is_for_next() { position } else { document.start_of(position) };
            return document.splice(first..position + 1, &[]);
        }
        IssueKind::InvertsFlat => return mirrored(line, document, &issue.detail),
        IssueKind::Constant => return written_out(line, document),
        IssueKind::SameControls
        | IssueKind::SameCorners
        | IssueKind::Crossed
        | IssueKind::Concave
        | IssueKind::Bent
        | IssueKind::SlightlyBent
        | IssueKind::FlatCorner => return in_place_of(id, reshaped(line, issue, subject)),
        IssueKind::WordCount => Some(fitted(line.text())),
        IssueKind::Slash => with(NAME, &|word| word.replace('/', "\\")),
        IssueKind::UpperCase => with(NAME, &str::to_lowercase),
        IssueKind::CertifiesClipping => {
            let is_kept = match line.meaning() {
                // Backs are left out anyway behind a line that tells the direction.
                Meaning::Facing(Facing { clockwise: Some(_), .. }) => |word: &&str| *word != "CLIP",
                _ => |word: &&str| *word != "CERTIFY",
            };
            Some(line.text().split_ascii_whitespace().filter(is_kept).collect::<Vec<_>>().join(" "))
        }
        IssueKind::MixedColour => {
            let mix = |word: &str| subject.palette.surface(Colour::parse(word)?);
            let direct = |[red, green, blue, _]: [u8; 4]| Colour::Direct([red, green, blue]).to_string();
            with(COLOUR, &|word| mix(word).map_or_else(|| word.to_owned(), direct))
        }
        IssueKind::EdgeColour => with(COLOUR, &|_| Colour::EDGE.to_string()),
        IssueKind::FaceColour => with(COLOUR, &|_| Colour::MAIN.to_string()),
        IssueKind::Exponent => Some(without_exponents(line.text())),
        IssueKind::CommentStroke => with(1..=1, &|_| "//".to_owned()),
        IssueKind::StrayLine => {
            let words: Vec<&str> = line.text().split_ascii_whitespace().skip(1).collect();
            Some(HeaderField::Comment.line(&words.join(" ")))
        }
        IssueKind::Flattened => restored(line),
        IssueKind::StretchedFlat => unstretched(line, &issue.detail),
        IssueKind::Moved => followed(line, subject),
        _ => return header::repair(issue, subject),
    };
    text.map(|text| Change::Replace(id, text)).into_iter().collect()
}

/// Lets other lines stand where one was.
pub(crate) fn in_place_of(line: LineId, mut texts: Vec<String>) -> Edit {
    let rest = texts.split_off(texts.len().min(1));
    let first = texts.pop().map_or(Change::Remove(line), |text| Change::Replace(line, text));
    [first].into_iter().chain((!rest.is_empty()).then_some(Change::Insert(Place::After(line), rest))).collect()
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
    let lost = lost_axes(&matrix);
    let is_lost = |at: usize| [5, 9, 13].into_iter().zip(lost).any(|(diagonal, is_lost)| at == diagonal && is_lost);
    Some(with_words(line.text(), |at, _| is_lost(at).then(|| "1".to_owned())))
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
fn unstretched(line: &Line, detail: &Detail) -> Option<String> {
    let (Meaning::Reference(reference), Detail::Axis(axis)) = (line.meaning(), detail) else { return None };
    let rows = [[0, 2, 1], [1, 0, 2], [2, 1, 0]][*axis];
    let old = reference.placement.matrix.columns()[*axis];
    let tried = rows.iter().map(|row| {
        let mut column = Vector::ZERO;
        column[*row] = if old[*row].is_negative() { -Decimal::ONE } else { Decimal::ONE };
        with_column(reference, *axis, column)
    });
    let is_good = |tried: &Reference| tried.placement.matrix.map(Decimal::to_f32).determinant().abs() >= FLATTENED;
    tried.into_iter().find(is_good).map(|reference| reference.to_string())
}

/// A reference to the file that a moved one names, through as many steps as it takes.
fn followed(line: &Line, subject: &Subject<'_>) -> Option<String> {
    let Meaning::Reference(reference) = line.meaning() else { return None };
    let mut reference = (**reference).clone();
    for _ in 0..DEEPEST {
        let Found::Here(_, definition) = subject.library.find(&reference.name) else { return None };
        if !is_moved(&definition) {
            return Some(reference.to_string());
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
    let next = document.position(line.id()).and_then(|at| document.text_behind(at));
    let (Some((_, next)), Detail::Axis(axis)) = (next, detail) else { return Edit::default() };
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
        let other = match line.meaning() {
            Meaning::Constant(other) => Some(other),
            Meaning::Shape(_) | Meaning::Reference(_) | Meaning::Solid(_) | Meaning::Faulty(_) => None,
            _ => continue,
        };
        let numbers = numbers(line.text());
        let text = with_words(line.text(), |at, word| match other {
            Some(_) => (at == 5).then(|| in_formula(word, name, value)),
            // The colour in front of the numbers can be a constant too.
            None if !(numbers.start() - 1..=*numbers.end()).contains(&at) => None,
            None if word == name => Some(value.to_owned()),
            None => (word.strip_prefix('-') == Some(name)).then(|| negative.clone()),
        });
        if text != line.text() {
            changes.push(Change::Replace(line.id(), text));
        }
        if other.is_some_and(|other| other.name == name) {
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
fn reshaped(line: &Line, issue: &Issue, subject: &Subject<'_>) -> Vec<String> {
    let Meaning::Shape(shape) = line.meaning() else { return vec![line.text().to_owned()] };
    let Some(all @ [a, b, c, d]) = shape.points().first_chunk().copied() else { return Vec::new() };
    let colour = shape.colour;
    // Two triangles along the line that starts at this corner, with an edge between them if it can ever be seen.
    let split = |corner: usize| {
        let [a, b, c, d] = if corner.is_multiple_of(2) { all } else { [b, c, d, a] };
        let edge = Shape::conditional(Colour::EDGE, [c, a], [b, d]);
        let is_seen = !is_never_seen(&[c, a, b, d].map(Vector::real));
        let faces = [[a, b, c], [c, d, a]].map(|corners| Shape::triangle(colour, corners));
        faces.into_iter().chain(is_seen.then_some(edge)).collect()
    };
    let quad = Quad::new(&all.map(Vector::real));
    let shapes: Vec<Shape> = match (issue.kind, &issue.detail) {
        (IssueKind::SameControls, _) => vec![Shape::line(colour, [a, b])],
        (IssueKind::Crossed, Detail::Swap(first)) => {
            let mut points = all;
            points.swap(*first, first + 1);
            vec![Shape::quad(colour, points)]
        }
        (IssueKind::Concave, _) => split(quad.inward_corner().unwrap_or_default()),
        (IssueKind::Bent | IssueKind::SlightlyBent, _) => {
            let bend = quad.bend();
            split(usize::from(bend.min(180.0 - bend) <= subject.limits.error))
        }
        (IssueKind::FlatCorner, _) => match quad.straight_corners()[..] {
            [corner] if is_shared(all[corner], subject.document) => split(corner),
            [corner] => vec![Shape::triangle(colour, std::array::from_fn(|step| all[(corner + 1 + step) % 4]))],
            _ => Vec::new(),
        },
        _ => {
            let is_last = |at: &usize| !is_same_point(all[*at].real(), all[(at + 1) % 4].real());
            let left: Vec<Point> = (0..4).filter(is_last).map(|at| all[at]).collect();
            Shape::new(ShapeKind::Triangle, colour, &left).into_iter().collect()
        }
    };
    shapes.iter().map(ToString::to_string).collect()
}

/// Whether more than one surface has this corner.
fn is_shared(corner: Point, document: &Document) -> bool {
    let key = VertexKey::new(corner);
    let has_it = |shape: &Shape| shape.kind().is_face() && shape.points().iter().any(|at| VertexKey::new(*at) == key);
    let faces = document.lines().filter(|line| matches!(line.meaning(), Meaning::Shape(shape) if has_it(shape)));
    faces.take(2).count() > 1
}
